use super::*;

pub(super) async fn handle(
    State(app): State<Arc<Probe>>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> Response {
    if headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        != Some(&app.internal_token)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    finish(&app, input)
}

pub(super) fn finish(app: &Probe, input: Value) -> Response {
    let now = chrono::Utc::now();
    let preset = input.get("presetId").cloned().unwrap_or(Value::Null);
    let Some(result) = response(input, now.timestamp_millis() as u64, app.keys.len() as u64) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if env::var("AUDIT_LOG").as_deref() == Ok("1") {
        let speed = &result["speed"];
        println!(
            "{}",
            json!({
                "kind":"visual-coach-analyze","ts":now.to_rfc3339_opts(chrono::SecondsFormat::Millis,true),
                "mode":result["profile"]["title"],"presetId":preset,
                "regions":result["annotations"].as_array().map(Vec::len),
                "tokens":speed["totalTokens"],"tokensPerSecond":speed["tokensPerSecond"],
                "wallClockMs":speed["wallClockMs"],"keysUsed":speed["keysUsed"]
            })
        );
    }
    Json(result).into_response()
}

fn response(mut input: Value, now: u64, key_count: u64) -> Option<Value> {
    let records = input["records"].take();
    let start = input["startedAt"].as_u64()?;
    let speed = metrics::report(records.as_array()?, now.saturating_sub(start), key_count);
    let warnings = input["warnings"].take();
    let mut result = finalize(&mut input)?;
    result["profile"] = input["profile"].take();
    result["speed"] = speed;
    if warnings
        .as_array()
        .is_some_and(|entries| !entries.is_empty())
    {
        result["warnings"] = warnings;
    }
    Some(result)
}

fn finalize(input: &mut Value) -> Option<Value> {
    let sequence = input["profile"]["sequence"].as_bool()?;
    let scored = input["profile"]["scored"].as_bool()?;
    let overview = input["overview"].take();
    if let Some(items) = input["items"].as_array() {
        let built = items
            .iter()
            .map(|item| annotation::build(item, &input["profile"]))
            .collect::<Option<Vec<_>>>()?;
        input["annotations"] = Value::Array(built);
    }
    let annotations = input["annotations"].as_array_mut()?;
    if sequence {
        annotations.sort_by(|a, b| {
            let order = |v: &Value| {
                v["stepOrder"]
                    .as_f64()
                    .filter(|n| *n > 0.)
                    .unwrap_or(9007199254740991.)
            };
            order(a).total_cmp(&order(b))
        });
        for (index, annotation) in annotations.iter_mut().enumerate() {
            annotation["stepOrder"] = json!(index + 1);
        }
    }
    let score = if scored {
        overview["overallScore"]
            .as_f64()
            .or_else(|| {
                if annotations.is_empty() {
                    return None;
                }
                Some(
                    annotations
                        .iter()
                        .map(|a| a["score"].as_f64().unwrap_or(0.))
                        .sum::<f64>()
                        / annotations.len() as f64,
                )
            })
            .map(|n| ((n * 10. + 0.5).floor()) / 10.)
    } else {
        None
    };
    Some(
        json!({"annotations":annotations,"overallScore":score,"summary":overview["summary"].as_array().cloned().unwrap_or_default(),"tip":overview["tip"].as_str().unwrap_or("")}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn response_matches_frontend_fields() {
        let input = json!({"profile":{"title":"Guide","sequence":false,"scored":false},"items":[],"startedAt":125,"records":[],"warnings":["Grounding failed"]});
        let r = response(input.clone(), 225, 1).unwrap();
        assert_eq!(r["profile"], input["profile"]);
        assert_eq!(r["warnings"], input["warnings"]);
        assert_eq!(r["speed"]["wallClockMs"], 100);
        let mut successful = input;
        successful["warnings"] = json!([]);
        assert!(
            response(successful, 225, 1)
                .unwrap()
                .get("warnings")
                .is_none()
        );
    }
    #[test]
    fn resolves_missing_overview_and_stably_orders_ties() {
        let result = finalize(&mut json!({"profile":{"scored":true,"sequence":true},"annotations":[{"id":"a","stepOrder":0,"score":1},{"id":"b","stepOrder":2,"score":5},{"id":"c","stepOrder":2,"score":7}]})).unwrap();
        assert_eq!(result["overallScore"], 4.3);
        assert_eq!(result["annotations"][0]["id"], "b");
        assert_eq!(result["annotations"][1]["id"], "c");
        assert_eq!(result["annotations"][2]["stepOrder"], 3);
        let result = finalize(&mut json!({"profile":{"scored":false,"sequence":false},"annotations":[],"overview":{"overallScore":8,"summary":["ok"],"tip":"tip"}})).unwrap();
        assert!(result["overallScore"].is_null());
        assert_eq!(result["summary"], json!(["ok"]));
    }
}
