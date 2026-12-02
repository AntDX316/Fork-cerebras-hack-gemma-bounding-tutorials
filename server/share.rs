use super::*;
use axum::{body::to_bytes, extract::Request};
fn error(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({"error":msg}))).into_response()
}
struct Image {
    bytes: Vec<u8>,
    mime: String,
    ext: String,
}
fn image(v: &Value) -> Option<Image> {
    let (mime, data) = v.as_str()?.strip_prefix("data:")?.split_once(";base64,")?;
    let ext = match mime {
        "image/png" => "png",
        "image/jpg" | "image/jpeg" => "jpg",
        "image/webp" => "webp",
        _ => return None,
    };
    if data.is_empty() {
        return None;
    }
    let bytes = STANDARD
        .decode(data)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(data))
        .ok()?;
    Some(Image {
        bytes,
        mime: mime.into(),
        ext: ext.into(),
    })
}
async fn put(
    client: &reqwest::Client,
    api: &str,
    token: &str,
    path: &str,
    mime: &str,
    body: Vec<u8>,
) -> Result<String, ()> {
    let request = client
        .put(api)
        .query(&[("pathname", path)])
        .bearer_auth(token)
        .header("x-api-version", "13")
        .header("x-vercel-blob-access", "public")
        .header("x-content-type", mime)
        .header("content-type", mime)
        .header("x-content-length", body.len());
    let reply = request
        .body(body)
        .send()
        .await
        .map_err(|_| ())?
        .error_for_status()
        .map_err(|_| ())?
        .json::<Value>()
        .await
        .map_err(|_| ())?;
    reply["url"].as_str().map(str::to_owned).ok_or(())
}
pub(super) async fn handle(State(app): State<Arc<Probe>>, req: Request) -> Response {
    let headers = req.headers();
    let ip = ["x-forwarded-for", "x-real-ip", "cf-connecting-ip"]
        .iter()
        .filter_map(|k| {
            headers
                .get(*k)?
                .to_str()
                .ok()?
                .split(',')
                .next()
                .map(str::trim)
        })
        .find(|s| !s.is_empty())
        .unwrap_or("unknown");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    if let Some(end) = app.limit_window(&format!("share:{ip}"), now, 12, 60000) {
        let mut r = error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many share requests; please wait a moment.",
        );
        for (k, v) in [
            ("retry-after", (end - now).div_ceil(1000)),
            ("x-ratelimit-limit", 12),
            ("x-ratelimit-remaining", 0),
            ("x-ratelimit-reset", end.div_ceil(1000)),
        ] {
            r.headers_mut().insert(k, v.into());
        }
        return r;
    }
    let Some(token) = env::var("BLOB_READ_WRITE_TOKEN")
        .ok()
        .filter(|s| !s.is_empty())
    else {
        return error(
            StatusCode::NOT_IMPLEMENTED,
            "Sharing not configured (add a Vercel Blob store)",
        );
    };
    let origin = headers
        .get("x-share-origin")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| reqwest::Url::parse(s).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https"));
    let Some(origin) = origin else {
        return error(StatusCode::BAD_REQUEST, "Invalid share origin");
    };
    let Ok(bytes) = to_bytes(req.into_body(), 32 * 1024 * 1024).await else {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "Share payload too large");
    };
    let Ok(body) = serde_json::from_slice::<Value>(&bytes) else {
        return error(StatusCode::BAD_REQUEST, "Invalid JSON body");
    };
    let Some(scene) = image(&body["image"]) else {
        return error(StatusCode::BAD_REQUEST, "Missing or invalid image");
    };
    if !body["result"].is_object() && !body["result"].is_array() {
        return error(StatusCode::BAD_REQUEST, "Missing analysis result");
    }
    let manual = image(&body["manual"]);
    let og = image(&body["og"]);
    if scene.bytes.len()
        + manual.as_ref().map_or(0, |i| i.bytes.len())
        + og.as_ref().map_or(0, |i| i.bytes.len())
        > 16_000_000
    {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "Share payload too large");
    }
    let title = String::from_utf16_lossy(
        &body["title"]
            .as_str()
            .unwrap_or("Visual Coach result")
            .encode_utf16()
            .take(140)
            .collect::<Vec<_>>(),
    );
    let api = format!(
        "{}/",
        env::var("VERCEL_BLOB_API_URL")
            .unwrap_or_else(|_| "https://vercel.com/api/blob".into())
            .trim_end_matches('/')
    );
    let root = format!("shares/{}", uuid::Uuid::new_v4());
    let upload = async {
        let scene_url = put(
            &app.client,
            &api,
            &token,
            &format!("{root}/scene.{}", scene.ext),
            &scene.mime,
            scene.bytes,
        )
        .await?;
        let mut manifest =
            json!({"v":1,"title":title,"imageUrl":scene_url,"result":body["result"]});
        if let Some(i) = manual {
            manifest["manualUrl"] = json!(
                put(
                    &app.client,
                    &api,
                    &token,
                    &format!("{root}/manual.{}", i.ext),
                    &i.mime,
                    i.bytes
                )
                .await?
            );
        }
        let og_url = if let Some(i) = og {
            put(
                &app.client,
                &api,
                &token,
                &format!("{root}/og.png"),
                "image/png",
                i.bytes,
            )
            .await?
        } else {
            scene_url
        };
        manifest["ogUrl"] = json!(og_url);
        let manifest_url = put(
            &app.client,
            &api,
            &token,
            &format!("{root}/manifest.json"),
            "application/json",
            serde_json::to_vec(&manifest).map_err(|_| ())?,
        )
        .await?;
        let mut share = origin.join("/s").map_err(|_| ())?;
        share.query_pairs_mut().append_pair("d", &manifest_url);
        Ok::<_, ()>(json!({"shareUrl":share.as_str(),"imageUrl":og_url}))
    }
    .await;
    match upload {
        Ok(v) => Json(v).into_response(),
        Err(()) => error(StatusCode::INTERNAL_SERVER_ERROR, "Upload failed"),
    }
}
