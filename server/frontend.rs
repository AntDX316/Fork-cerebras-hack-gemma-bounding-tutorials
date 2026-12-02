use super::*;
use axum::{extract::Request, response::Html};
use tower_http::services::ServeDir;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

async fn shared(
    axum::Extension(template): axum::Extension<&'static str>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let manifest = manifest::load(params.get("d").map(String::as_str)).await;
    let legacy = params.get("img").filter(|s| s.starts_with("https://"));
    let title: String = manifest
        .as_ref()
        .and_then(|m| m["title"].as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| params.get("t").map(String::as_str))
        .unwrap_or("Visual Coach result")
        .chars()
        .take(140)
        .collect();
    let image = manifest
        .as_ref()
        .and_then(|m| m["ogUrl"].as_str())
        .or(legacy.map(String::as_str));
    let mut tags = format!(
        "<title>{} Â· Visual Coach</title><meta property=\"og:title\" content=\"{}\"><meta name=\"twitter:title\" content=\"{}\"><meta name=\"twitter:card\" content=\"summary_large_image\">",
        escape(&title),
        escape(&title),
        escape(&title)
    );
    if let Some(image) = image {
        tags.push_str(&format!("<meta property=\"og:image\" content=\"{}\"><meta name=\"twitter:image\" content=\"{}\">",escape(image),escape(image)))
    }
    let data = json!({"manifest":manifest,"legacyImg":legacy,"title":title})
        .to_string()
        .replace('<', "\\u003c");
    let Ok(html) = tokio::fs::read_to_string(template).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    Html(
        html.replace("<title>Visual Coach Â· Gemma 4 on Cerebras</title>", &tags)
            .replace(
                "</head>",
                &format!(
                    "<script id=\"share-data\" type=\"application/json\">{data}</script></head>"
                ),
            ),
    )
    .into_response()
}

async fn share_upload(state: State<Arc<Probe>>, mut req: Request) -> Response {
    let origin = env::var("PUBLIC_ORIGIN").ok().or_else(|| {
        let host = req.headers().get("host")?.to_str().ok()?;
        let scheme = if req
            .headers()
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            == Some("https")
        {
            "https"
        } else {
            "http"
        };
        Some(format!("{scheme}://{host}"))
    });
    req.headers_mut().remove("x-share-origin");
    if let Some(value) = origin.and_then(|s| s.parse().ok()) {
        req.headers_mut().insert("x-share-origin", value);
    }
    share::handle(state, req).await
}

pub(super) async fn serve(args: Vec<String>, dev: bool) -> Result<(), Box<dyn std::error::Error>> {
    let template = if dev { "index.html" } else { "dist/index.html" };
    tokio::fs::metadata(template)
        .await
        .map_err(|_| "Run npm run build before starting the Rust server")?;
    let mut host = "0.0.0.0".to_string();
    let mut port = env::var("PORT")
        .unwrap_or_else(|_| "3000".into())
        .parse::<u16>()?;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--hostname" | "-H" => host = args.next().ok_or("missing hostname")?,
            "--port" | "-p" => port = args.next().ok_or("missing port")?.parse()?,
            _ => return Err(format!("unknown start option {arg}").into()),
        }
    }
    let listener = tokio::net::TcpListener::bind(if dev {
        ("127.0.0.1", 0)
    } else {
        (host.as_str(), port)
    })
    .await?;
    let app = Router::new()
        .route("/api/health", get(health))
        .route("/api/chat", axum::routing::post(chat::handle))
        .route("/api/share", axum::routing::post(share_upload))
        .route("/api/analyze", axum::routing::post(analyze::public))
        .route("/s", get(shared))
        .route("/s/", get(shared))
        .fallback_service(ServeDir::new("dist"))
        .layer(axum::Extension(template))
        .with_state(Arc::new(Probe::new()));
    if dev {
        let origin = format!("http://{}", listener.local_addr()?);
        let mut vite = tokio::process::Command::new("deno")
            .args([
                "run",
                "-A",
                "--node-modules-dir=manual",
                "node_modules/vite/bin/vite.js",
                "--host",
                &host,
                "--port",
                &port.to_string(),
                "--strictPort",
            ])
            .env("VISUAL_COACH_DEV_ORIGIN", origin)
            .kill_on_drop(true)
            .spawn()?;
        tokio::select! {
            status=vite.wait()=>{if !status?.success(){return Err("Vite exited unsuccessfully".into())}},
            result=axum::serve(listener,app).into_future()=>result?,
            _=tokio::signal::ctrl_c()=>{}
        }
    } else {
        axum::serve(listener, app).await?;
    }
    Ok(())
}
