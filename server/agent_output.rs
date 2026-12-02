use serde_json::{Value, json};

fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|v| {
                if v.is_null() {
                    String::new()
                } else {
                    js_string(v)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
        _ => v.to_string(),
    }
}
fn string(v: &Value) -> String {
    if v.is_null() {
        String::new()
    } else {
        js_string(v)
    }
}
fn numeric(v: &Value) -> f64 {
    let n = match v {
        Value::Bool(b) => {
            if *b {
                1.
            } else {
                0.
            }
        }
        Value::Number(n) => n.as_f64().unwrap_or(0.),
        _ => string(v).trim().parse().unwrap_or(0.),
    };
    if n.is_finite() { n } else { 0. }
}
fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Null => false,
        Value::Number(_) => numeric(v) != 0.,
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
fn list(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(js_string)
        .filter(|s| !s.is_empty())
        .collect()
}
fn planner(p: &Value) -> Value {
    let label = |key: &str, fallback: &'static str| {
        p[key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
    };
    let style = match p["renderStyle"].as_str() {
        Some(s @ ("regions" | "steps")) => s,
        _ => "dots",
    };
    let scored = truthy(&p["scored"]);
    json!({"title":label("title","Visual guide"),"targetDescription":label("targetDescription","the main objects of interest in the image"),"renderStyle":style,"scored":scored,"scoreLabel":if scored{label("scoreLabel","Score")}else{""},"sequence":truthy(&p["sequence"])||style=="steps","research":truthy(&p["research"]),"summaryLabel":label("summaryLabel","What looks good")})
}
fn coach(p: &Value) -> Value {
    let facts: Vec<_> = p["facts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f.is_object())
        .filter_map(|f| {
            let label = string(&f["label"]);
            let value = string(&f["value"]);
            (!label.is_empty() || !value.is_empty()).then(|| json!({"label":label,"value":value}))
        })
        .collect();
    let coords: [f64; 4] = std::array::from_fn(|i| (numeric(&p["manualRef"][i]) + 0.5).floor());
    json!({"score":numeric(&p["score"]),"whatGood":list(&p["whatGood"]),"fix":string(&p["fix"]),"facts":facts,"stepOrder":(numeric(&p["stepOrder"])+0.5).floor().max(0.),"stepAction":string(&p["stepAction"]),"manualRef":coords})
}
pub(super) fn normalize(schema: &str, text: &str) -> Option<Option<Value>> {
    let convert: fn(&Value) -> Value = match schema {
        "task_profile" => planner,
        "coach_item" => coach,
        "overview" => {
            |p| json!({"overallScore":numeric(&p["overallScore"]),"summary":list(&p["summary"]),"tip":string(&p["tip"])})
        }
        _ => return None,
    };
    Some(super::grounding::parse(text).map(|p| convert(&p)))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handles_partial_structured_results() {
        let p = normalize("task_profile", r#"{"renderStyle":"steps","scored":true,"#)
            .unwrap()
            .unwrap();
        assert_eq!(p["sequence"], true);
        assert_eq!(p["scoreLabel"], "Score");
        let p = normalize(
            "coach_item",
            r#"{"manualRef":[-1.5,"4.6"],"facts":[{},{"value":"six"}]}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!(p["manualRef"], json!([-1., 5., 0., 0.]));
        assert_eq!(p["facts"].as_array().unwrap().len(), 1);
        assert_eq!(normalize("overview", "invalid"), Some(None));
    }
}
