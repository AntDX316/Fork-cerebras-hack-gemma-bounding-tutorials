use super::*;
use axum::{body::to_bytes, extract::Request};
use std::time::Duration;

pub(super) async fn handle(State(app): State<Arc<Probe>>, req: Request) -> Response {
    if req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        != Some(app.internal_token.as_str())
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(bytes) = to_bytes(req.into_body(), 32 * 1024 * 1024).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let Ok(input) = serde_json::from_slice::<Value>(&bytes) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if !input["body"]["messages"].is_array() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if app.keys.is_empty() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let index = input["clientIndex"]
        .as_u64()
        .map(|v| v as usize)
        .unwrap_or_else(|| app.next.fetch_add(1, Ordering::Relaxed))
        % app.keys.len();
    for attempt in 0..3 {
        let result = app
            .client
            .post(&app.endpoint)
            .bearer_auth(&app.keys[index])
            .json(&input["body"])
            .send()
            .await;
        let mut delay = Duration::from_millis(500 * (1 << attempt));
        if let Ok(res) = result {
            let status = res.status();
            if status.is_success() {
                let Ok(raw) = res.json::<Value>().await else {
                    return StatusCode::BAD_GATEWAY.into_response();
                };
                return Json(json!({"content":raw["choices"][0]["message"]["content"].as_str().unwrap_or(""),"timeInfo":raw.get("time_info").filter(|v|!v.is_null()).cloned().unwrap_or(json!({})),"usage":raw.get("usage").filter(|v|!v.is_null()).cloned().unwrap_or(json!({})),"clientIndex":index,"raw":raw})).into_response();
            }
            if attempt == 2
                || !(status.is_server_error() || matches!(status.as_u16(), 408 | 409 | 429))
            {
                return status.into_response();
            }
            if let Some(seconds) = res
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|s| *s <= 60)
            {
                delay = Duration::from_secs(seconds);
            }
        } else if attempt == 2 {
            return StatusCode::BAD_GATEWAY.into_response();
        }
        tokio::time::sleep(delay).await;
    }
    StatusCode::BAD_GATEWAY.into_response()
}
