use serde_json::{json, Value};
use std::{env, error::Error};

const SIMPLE: &str = "Explain in one sentence why the sky is blue.";
const HARD: &str = "A bat and ball cost $1.10 total. The bat costs $1.00 more than the ball. How much is the ball? Think step by step, then give the number.";

fn body(model: &str, kind: &str, effort: &str, cap: u32) -> Value {
    let prompt = if kind == "HARD" { HARD } else { SIMPLE };
    let mut request = json!({"model": model, "messages":[{"role":"user","content":prompt}],
        "max_completion_tokens":cap,"temperature":0.2,"top_p":1,"reasoning_effort":effort});
    if kind == "json" {
        request["response_format"] = json!({"type":"json_schema","json_schema":{
            "name":"answer","strict":true,"schema":{"type":"object","additionalProperties":false,
            "properties":{"answer":{"type":"string"},"confidence":{"type":"number"}},
            "required":["answer","confidence"]}}});
    }
    request
}

fn report(label: &str, data: &Value) {
    let choice = &data["choices"][0];
    let msg = &choice["message"];
    let reasoning = msg["reasoning"]
        .as_str()
        .or(msg["reasoning_content"].as_str())
        .unwrap_or("");
    let usage = &data["usage"];
    let content = msg["content"]
        .as_str()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let time = data["time_info"]["total_time"]
        .as_f64()
        .map(|x| format!("{x:.3}"))
        .unwrap_or_else(|| "undefined".into());
    let tokens = usage["completion_tokens_details"]["reasoning_tokens"]
        .as_u64()
        .map(|x| x.to_string())
        .unwrap_or_else(|| "—".into());
    println!("{label:<22} | finish: {:6} | reason: {} len: {:5} | rtoks: {tokens:>5} | ctoks: {:4} | t: {time} | content: {}",
        choice["finish_reason"].as_str().unwrap_or("undefined"), if reasoning.is_empty() {"no"} else {"YES"},
        reasoning.encode_utf16().count(), usage["completion_tokens"], content.chars().take(60).collect::<String>());
    if label == "text effort=none" {
        if let Some(fields) = msg.as_object() {
            println!(
                "   msgKeys: {}",
                fields.keys().cloned().collect::<Vec<_>>().join(",")
            );
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    if std::path::Path::new(".env.local").exists() {
        dotenvy::from_filename(".env.local")?;
    }
    let keys = env::var("CEREBRAS_API_KEYS").or_else(|_| env::var("CEREBRAS_API_KEY"))?;
    let key = keys.split(',').next().unwrap_or("").trim();
    if key.is_empty() {
        return Err("Missing Cerebras API key".into());
    }
    let base =
        env::var("CEREBRAS_BASE_URL").unwrap_or_else(|_| "https://api.cerebras.ai/v1".into());
    let endpoint = format!(
        "{}/v1/chat/completions",
        base.trim_end_matches('/').trim_end_matches("/v1")
    );
    let model = env::var("CEREBRAS_MODEL").unwrap_or_else(|_| "gemma-4-31b".into());
    println!("model: {model} | endpoint: {endpoint}");
    for (kind, effort, cap) in [
        ("text", "none", 2048),
        ("text", "low", 2048),
        ("text", "medium", 2048),
        ("text", "high", 2048),
        ("json", "none", 2048),
        ("json", "low", 2048),
        ("json", "high", 2048),
        ("HARD", "low", 4096),
        ("HARD", "high", 4096),
        ("HARD", "high", 96),
    ] {
        let mut label = format!("{kind} effort={effort}");
        if cap == 96 {
            label.push_str(" cap96");
        }
        let response = ureq::post(&endpoint)
            .header("Authorization", &format!("Bearer {key}"))
            .send_json(body(&model, kind, effort, cap))
            .and_then(|mut r| r.body_mut().read_json::<Value>());
        match response {
            Ok(data) => report(&label, &data),
            Err(error) => println!("{label} ERROR: {error}"),
        }
    }
    Ok(())
}
