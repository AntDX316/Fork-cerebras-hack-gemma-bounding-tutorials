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
    let req_path = req.uri().path().to_owned();
    let Ok(bytes) = to_bytes(req.into_body(), 32 * 1024 * 1024).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let Ok(input) = serde_json::from_slice::<Value>(&bytes) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match run(&app, &req_path, input).await {
        Ok(result) => Json(result).into_response(),
        Err(status) => status.into_response(),
    }
}

pub(super) async fn run(app: &Probe, req_path: &str, input: Value) -> Result<Value, StatusCode> {
    let grounding = req_path == "/internal/grounding";
    let constructor: Option<fn(&str, &Value) -> Option<Value>> = match req_path {
        "/internal/coach" => Some(crate::coach::request),
        "/internal/planner" => Some(crate::planner::request),
        "/internal/overview" => Some(crate::overview::request),
        "/internal/grounding" => Some(crate::grounding::request),
        _ => None,
    };
    let input = if let Some(build) = constructor {
        let Some(body) = build(&app.model, &input) else {
            return Err(StatusCode::BAD_REQUEST);
        };
        json!({"body":body,"clientIndex":input["clientIndex"]})
    } else {
        input
    };
    if !input["body"]["messages"].is_array() {
        return Err(StatusCode::BAD_REQUEST);
    }
    if app.keys.is_empty() {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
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
                    return Err(StatusCode::BAD_GATEWAY);
                };
                let content = raw["choices"][0]["message"]["content"]
                    .as_str()
                    .unwrap_or("");
                let mut reply = json!({"timeInfo":raw.get("time_info").filter(|v|!v.is_null()).cloned().unwrap_or(json!({})),"usage":raw.get("usage").filter(|v|!v.is_null()).cloned().unwrap_or(json!({})),"clientIndex":index});
                if grounding {
                    let Some(regions) = crate::grounding::regions(content) else {
                        return Err(StatusCode::BAD_GATEWAY);
                    };
                    reply["regions"] = json!(regions);
                } else {
                    let schema = input["body"]["response_format"]["json_schema"]["name"]
                        .as_str()
                        .unwrap_or("");
                    if let Some(output) = crate::agent_output::normalize(schema, content) {
                        let Some(output) = output else {
                            return Err(StatusCode::BAD_GATEWAY);
                        };
                        reply["normalized"] = output;
                    }
                    reply["content"] = json!(content);
                    reply["raw"] = raw;
                }
                return Ok(reply);
            }
            if attempt == 2
                || !(status.is_server_error() || matches!(status.as_u16(), 408 | 409 | 429))
            {
                return Err(status);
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
            return Err(StatusCode::BAD_GATEWAY);
        }
        tokio::time::sleep(delay).await;
    }
    Err(StatusCode::BAD_GATEWAY)
}
