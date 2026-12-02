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
    let records = input["records"].as_array();
    let start = input["startedAt"].as_u64();
    let key_count = app.keys.len() as u64;
    let records = records.cloned();
    match finalize(input) {
        Some(mut result) => {
            if let (Some(records), Some(start)) = (records, start) {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
                result["speed"] = metrics::report(&records, now.saturating_sub(start), key_count);
            }
            Json(result).into_response()
        }
        None => StatusCode::BAD_REQUEST.into_response(),
    }
}

fn finalize(mut input: Value) -> Option<Value> {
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
    fn resolves_missing_overview_and_stably_orders_ties() {
        let result = finalize(json!({"profile":{"scored":true,"sequence":true},"annotations":[{"id":"a","stepOrder":0,"score":1},{"id":"b","stepOrder":2,"score":5},{"id":"c","stepOrder":2,"score":7}]})).unwrap();
        assert_eq!(result["overallScore"], 4.3);
        assert_eq!(result["annotations"][0]["id"], "b");
        assert_eq!(result["annotations"][1]["id"], "c");
        assert_eq!(result["annotations"][2]["stepOrder"], 3);
        let result = finalize(json!({"profile":{"scored":false,"sequence":false},"annotations":[],"overview":{"overallScore":8,"summary":["ok"],"tip":"tip"}})).unwrap();
        assert!(result["overallScore"].is_null());
        assert_eq!(result["summary"], json!(["ok"]));
    }
}
