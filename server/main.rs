mod agent_output;
mod analyze;
mod analyze_input;
mod annotation;
mod chat;
mod coach;
mod completions;
mod finalize;
mod frontend;
mod grounding;
mod manifest;
mod metrics;
mod overview;
mod planner;
mod research;
mod share;
use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    env,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

struct Probe {
    internal_token: String,
    client: reqwest::Client,
    keys: Vec<String>,
    endpoint: String,
    model: String,
    next: AtomicUsize,
    limits: Mutex<HashMap<String, (u32, u64)>>,
}
impl Probe {
    fn new() -> Self {
        let keys = env::var("CEREBRAS_API_KEYS")
            .or_else(|_| env::var("CEREBRAS_API_KEY"))
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let base =
            env::var("CEREBRAS_BASE_URL").unwrap_or_else(|_| "https://api.cerebras.ai/v1".into());
        Self {
            client: reqwest::Client::new(),
            internal_token: uuid::Uuid::new_v4().to_string(),
            keys,
            endpoint: format!(
                "{}/v1/chat/completions",
                base.trim_end_matches('/').trim_end_matches("/v1")
            ),
            model: env::var("CEREBRAS_MODEL").unwrap_or_else(|_| "gemma-4-31b".into()),
            next: 0.into(),
            limits: Mutex::default(),
        }
    }
    async fn ask(&self, content: Value, cap: u32) -> Option<(String, Value)> {
        if self.keys.is_empty() {
            return None;
        }
        let i = self.next.fetch_add(1, Ordering::Relaxed) % self.keys.len();
        let data:Value=self.client.post(&self.endpoint).bearer_auth(&self.keys[i]).json(&json!({"model":self.model,"messages":[{"role":"user","content":content}],"temperature":0.2,"top_p":1,"max_completion_tokens":cap})).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
        Some((
            data["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or("")
                .into(),
            data.get("time_info").cloned().unwrap_or(json!({})),
        ))
    }
    fn limit(&self, ip: &str, now: u64) -> Option<u64> {
        self.limit_window(ip, now, 6, 600000)
    }
    fn limit_window(&self, ip: &str, now: u64, max: u32, window: u64) -> Option<u64> {
        let mut entries = self.limits.lock().unwrap();
        entries.retain(|_, (_, end)| *end > now);
        let (count, end) = entries.entry(ip.into()).or_insert((0, now + window));
        if *count >= max {
            return Some(*end);
        }
        *count += 1;
        None
    }
}
async fn health(
    State(app): State<Arc<Probe>>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let mut body = json!({"keysConfigured":app.keys.len().max(1)});
    if query.get("live").map(String::as_str) != Some("1") {
        body["hint"] = json!("append ?live=1 to run live Cerebras text + image probes");
        return Json(body).into_response();
    }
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
        .find(|v| !v.is_empty())
        .unwrap_or("unknown");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    if let Some(end) = app.limit(ip, now) {
        let mut r = (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({"error":"Too many live health checks; please wait before trying again."})),
        )
            .into_response();
        for (k, v) in [
            ("retry-after", (end - now).div_ceil(1000)),
            ("x-ratelimit-limit", 6),
            ("x-ratelimit-remaining", 0),
            ("x-ratelimit-reset", end.div_ceil(1000)),
        ] {
            r.headers_mut().insert(k, v.into());
        }
        return r;
    }
    body["textOk"] = json!(false);
    if let Some((sample, timing)) = app
        .ask(json!("Reply with exactly the word \"ok\"."), 10)
        .await
    {
        body["textOk"] = json!(sample.to_ascii_lowercase().contains("ok"));
        body["textSample"] = json!(sample);
        body["textTimeInfo"] = timing;
    }
    let image = format!(
        "data:image/png;base64,{}",
        STANDARD.encode(include_bytes!("../public/test-pattern.png"))
    );
    body["imageOk"] = json!(false);
    if let Some((sample,timing))=app.ask(json!([{"type":"text","text":"List the colors in this image. Briefly."},{"type":"image_url","image_url":{"url":image}}]),40).await{
    body["imageOk"]=json!(true);body["imageSample"]=json!(sample);body["imageTimeInfo"]=timing;
 }
    Json(body).into_response()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "start".into());
    if !matches!(mode.as_str(), "dev" | "start" | "health") {
        return Err("Expected dev, start or health".into());
    }
    let _ = dotenvy::from_filename(".env.local");
    let _ = dotenvy::dotenv();
    if mode == "start" {
        return frontend::serve(args.collect()).await;
    }
    let address = if mode == "health" {
        env::var("HEALTH_ADDR").unwrap_or_else(|_| "127.0.0.1:3001".into())
    } else {
        "127.0.0.1:0".into()
    };
    let listener = tokio::net::TcpListener::bind(address).await?;
    let addr = listener.local_addr()?;
    let state = Arc::new(Probe::new());
    let app = Router::new()
        .route("/internal/research", axum::routing::post(research::handle))
        .route("/internal/finalize", axum::routing::post(finalize::handle))
        .route(
            "/internal/planner",
            axum::routing::post(completions::handle),
        )
        .route(
            "/internal/overview",
            axum::routing::post(completions::handle),
        )
        .route("/internal/coach", axum::routing::post(completions::handle))
        .route("/internal/analyze", axum::routing::post(analyze::handle))
        .route("/internal/manifest", get(manifest::handle))
        .route("/api/health", get(health))
        .route("/api/share", axum::routing::post(share::handle))
        .route("/api/chat", axum::routing::post(chat::handle))
        .route(
            "/internal/completions",
            axum::routing::post(completions::handle),
        )
        .route(
            "/internal/grounding",
            axum::routing::post(completions::handle),
        )
        .with_state(state.clone());
    let server = axum::serve(listener, app);
    if mode == "health" {
        server.await?;
        return Ok(());
    }
    let mut next = tokio::process::Command::new("node")
        .args(["node_modules/next/dist/bin/next", &mode])
        .args(args)
        .env("VISUAL_COACH_HEALTH_ORIGIN", format!("http://{addr}"))
        .env("VISUAL_COACH_NATIVE_TOKEN", &state.internal_token)
        .kill_on_drop(true)
        .spawn()?;
    tokio::select! {status=next.wait()=>{if !status?.success(){return Err("Next.js exited unsuccessfully".into());}},res=server.into_future()=>res?,_=tokio::signal::ctrl_c()=>{}}
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_limit_expires_and_isolates_clients() {
        let app = Probe::new();
        for _ in 0..6 {
            assert_eq!(app.limit("one", 123), None);
        }
        assert_eq!(app.limit("one", 124), Some(600123));
        assert_eq!(app.limit("two", 124), None);
        assert_eq!(app.limit("one", 600123), None);
    }
}
