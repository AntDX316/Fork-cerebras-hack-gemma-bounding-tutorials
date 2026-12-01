use serde_json::{json, Value};
use std::{env, error::Error};

const QUERY: &str = "lat pulldown machine how to use which muscles";

fn display(results: &Value) -> String {
    let mut output = format!("query: {QUERY}\n");
    for result in results["results"].as_array().into_iter().flatten() {
        let title: String = result["title"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(70)
            .collect();
        let url = result["url"].as_str().unwrap_or_default();
        let content = result["summary"]
            .as_str()
            .or(result["text"].as_str())
            .unwrap_or_default();
        let line: String = content
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(110)
            .collect();
        output.push_str(&format!("• {title} → {url}\n    {line}\n"));
    }
    output
}

fn main() -> Result<(), Box<dyn Error>> {
    if std::path::Path::new(".env.local").exists() {
        dotenvy::from_filename(".env.local")?;
    }
    let key = env::var("EXA_API_KEY")?;
    let mut response = ureq::post("https://api.exa.ai/search")
        .header("x-api-key", &key)
        .send_json(json!({"query":QUERY,"numResults":3,"contents":{"text":{"maxCharacters":600},"summary":{}}}))?;
    let results: Value = response.body_mut().read_json()?;
    print!("{}", display(&results));
    Ok(())
}

#[test]
fn formats_summary_and_text_fallback() {
    let results = json!({"results":[{"title":"A","url":"u","text":"ignore","summary":"a\nb"},{"url":"v","text":"x  y"}]});
    assert_eq!(
        display(&results),
        format!("query: {QUERY}\n• A → u\n    a b\n•  → v\n    x y\n")
    );
}
