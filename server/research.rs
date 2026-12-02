use super::*;
use std::collections::HashSet;

fn query(label: &str, intent: &str) -> String {
    let input = format!("{label} {intent}").to_lowercase();
    let mut seen = HashSet::new();
    input
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| word.len() > 2 && seen.insert(*word))
        .take(14)
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect()
}

fn normalize(raw: &Value) -> Option<Value> {
    let results = raw["results"].as_array()?.iter();
    let mut citations = Vec::new();
    let mut lines = Vec::new();
    for (index, row) in results.enumerate() {
        let title = row["title"].as_str();
        let url = row["url"].as_str();
        let summary = row["summary"].as_str();
        let text = row["text"].as_str();
        let excerpt = |limit| text.map(|s| s.chars().take(limit).collect::<String>());
        let mut citation =
            json!({"title":title.or(url).unwrap_or("source"), "url":url.unwrap_or("")});
        if let Some(snippet) = summary.map(str::to_owned).or_else(|| excerpt(200)) {
            citation["snippet"] = json!(snippet);
        }
        citations.push(citation);
        lines.push(format!(
            "[{}] {}: {}",
            index + 1,
            title.unwrap_or(""),
            summary
                .map(str::to_owned)
                .or_else(|| excerpt(400))
                .unwrap_or_default()
        ));
    }
    (!citations.is_empty()).then(|| json!({"citations":citations,"context":lines.join("\n")}))
}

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
    match search(
        &app,
        input["label"].as_str().unwrap_or(""),
        input["intent"].as_str().unwrap_or(""),
    )
    .await
    {
        Some(result) => Json(result).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

pub(super) async fn search(app: &Probe, label: &str, intent: &str) -> Option<Value> {
    let q = query(label, intent);
    let Ok(key) = env::var("EXA_API_KEY") else {
        return None;
    };
    if q.is_empty() || key.trim().is_empty() {
        return None;
    }
    let Ok(res) = app.client.post("https://api.exa.ai/search").header("x-api-key",key)
        .timeout(std::time::Duration::from_secs(30))
        .json(&json!({"query":q,"numResults":3,"contents":{"text":{"maxCharacters":600},"summary":{}}})).send().await else {return None};
    if res.status().is_success() {
        if let Ok(raw) = res.json::<Value>().await {
            if let Some(result) = normalize(&raw) {
                return Some(result);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn research_contract() {
        assert_eq!(
            query("Row-Machine", "How to use row machine"),
            "row machine how use"
        );
        assert_eq!(normalize(&json!({"results":[]})), None);
        let result = normalize(&json!({"results":[{"title":"Guide","text":"excerpt"},{"url":"example","summary":"summary"}]})).unwrap();
        assert_eq!(result["context"], "[1] Guide: excerpt\n[2] : summary");
        assert_eq!(result["citations"][1]["title"], "example");
    }
}
