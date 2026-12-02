use super::*;
use axum::{
    body::{Body, Bytes, to_bytes},
    extract::Request,
};
use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use std::convert::Infallible;

fn messages(raw: &Value) -> Option<Value> {
    let question = raw.get("question")?.as_str()?;
    if question.is_empty() || question.encode_utf16().count() > 2000 {
        return None;
    }
    let mut system="You are a concise visual coach. Answer the user's follow-up question about the analysis. Be specific and practical.".to_owned();
    if let Some(context) = raw.get("context") {
        let context = context.as_str()?;
        if context.encode_utf16().count() > 8000 {
            return None;
        }
        if !context.is_empty() {
            system.push_str("\n\nAnalysis context:\n");
            system.push_str(context);
        }
    }
    let mut parts = vec![json!({"type":"text","text":question})];
    if let Some(image) = raw.get("image") {
        let image = image.as_str()?;
        let (kind, data) = image.split_once(";base64,")?;
        if image.len() > 12000000
            || !matches!(
                kind,
                "data:image/png" | "data:image/jpg" | "data:image/jpeg" | "data:image/webp"
            )
            || data.is_empty()
            || !data
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        {
            return None;
        }
        parts.push(json!({"type":"image_url","image_url":{"url":image}}));
    }
    Some(json!([{"role":"system","content":system},{"role":"user","content":parts}]))
}

pub(super) async fn handle(State(app): State<Arc<Probe>>, req: Request) -> Response {
    let ip = ["x-forwarded-for", "x-real-ip", "cf-connecting-ip"]
        .iter()
        .filter_map(|k| {
            req.headers()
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
    if let Some(end) = app.limit_window(&format!("chat:{ip}"), now, 20, 60000) {
        let mut r = (
            StatusCode::TOO_MANY_REQUESTS,
            "Too many requests; please wait a moment.",
        )
            .into_response();
        for (k, v) in [
            ("retry-after", (end - now).div_ceil(1000)),
            ("x-ratelimit-limit", 20),
            ("x-ratelimit-remaining", 0),
            ("x-ratelimit-reset", end.div_ceil(1000)),
        ] {
            r.headers_mut().insert(k, v.into());
        }
        return r;
    }
    let Ok(bytes) = to_bytes(req.into_body(), 13_000_000).await else {
        return (StatusCode::BAD_REQUEST, "Invalid request").into_response();
    };
    let Ok(raw) = serde_json::from_slice(&bytes) else {
        return (StatusCode::BAD_REQUEST, "Invalid JSON").into_response();
    };
    let Some(messages) = messages(&raw) else {
        return (StatusCode::BAD_REQUEST, "Invalid request").into_response();
    };
    let stream = async_stream::stream! {
        let token=|s:String|Ok::<Bytes,Infallible>(Bytes::from(s));
        if app.keys.is_empty(){yield token("\n\n[error: No Cerebras API key configured]".into());return;}
        let index=app.next.fetch_add(1,Ordering::Relaxed)%app.keys.len();
        let response=app.client.post(&app.endpoint).bearer_auth(&app.keys[index]).json(&json!({"model":app.model,"messages":messages,"stream":true,"max_completion_tokens":1024,"temperature":0.2,"top_p":1,"reasoning_effort":"low"})).send().await;
        let Ok(response)=response.and_then(|r|r.error_for_status()) else{yield token("\n\n[error: Cerebras request failed]".into());return;};
        let mut events=response.bytes_stream().eventsource();
        while let Some(event)=events.next().await{
            let Ok(event)=event else{yield token("\n\n[error: stream failed]".into());return;};
            if event.data.trim()=="[DONE]"{break;}
            let Ok(chunk)=serde_json::from_str::<Value>(&event.data)else{yield token("\n\n[error: invalid Cerebras response]".into());return;};
            if !chunk["error"].is_null(){yield token("\n\n[error: Cerebras stream failed]".into());return;}
            if let Some(text)=chunk["choices"][0]["delta"]["content"].as_str().filter(|s|!s.is_empty()){yield token(text.into());}
        }
    };
    Response::builder()
        .header("content-type", "text/plain; charset=utf-8")
        .header("cache-control", "no-cache, no-transform")
        .body(Body::from_stream(stream))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_browser_payload() {
        assert!(messages(&json!({"question":"😀".repeat(1001)})).is_none());
        assert!(messages(&json!({"question":"q","image":"https://example.org/a.png"})).is_none());
        let m = messages(
            &json!({"question":"q","context":"prior","image":"data:image/webp;base64,QQ=="}),
        )
        .unwrap();
        assert!(m[0]["content"].as_str().unwrap().ends_with("prior"));
        assert_eq!(m[1]["content"][1]["type"], "image_url");
    }
}
