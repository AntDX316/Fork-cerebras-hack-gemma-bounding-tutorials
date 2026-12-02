use super::*;
use axum::extract::Query;

fn blob_url(raw: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(raw).ok()?;
    (url.scheme() == "https"
        && url.host_str()?.ends_with(".blob.vercel-storage.com")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port_or_known_default() == Some(443))
    .then_some(url)
}

pub(super) async fn handle(
    State(app): State<Arc<Probe>>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        != Some(&app.internal_token)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    match load(params.get("d").map(String::as_str)).await {
        Some(value) => Json(value).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
pub(super) async fn load(raw: Option<&str>) -> Option<Value> {
    let url = blob_url(raw?)?;
    static CLIENT: std::sync::LazyLock<reqwest::Client> = std::sync::LazyLock::new(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() < 5 && blob_url(attempt.url().as_str()).is_some() {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .expect("manifest HTTP client")
    });
    let Ok(response) = CLIENT.get(url).send().await else {
        return None;
    };
    if !response.status().is_success() {
        return None;
    }
    let Ok(manifest) = response.json::<Value>().await else {
        return None;
    };
    if !manifest["result"].is_object() || manifest["imageUrl"].as_str().is_none_or(str::is_empty) {
        return None;
    }
    Some(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_uses_https_blob_hosts() {
        assert!(blob_url("https://a.public.blob.vercel-storage.com/file.json").is_some());
        for url in [
            "https://blob.vercel-storage.com.example.org/f",
            "http://a.blob.vercel-storage.com/f",
            "https://example.org/f",
            "https://a.blob.vercel-storage.com:444/f",
        ] {
            assert!(blob_url(url).is_none())
        }
    }
}
