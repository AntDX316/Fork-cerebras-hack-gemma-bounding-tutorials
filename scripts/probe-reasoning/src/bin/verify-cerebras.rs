use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::{env, error::Error, fs, io::ErrorKind, time::Instant};

fn main() -> Result<(), Box<dyn Error>> {
    if std::path::Path::new(".env.local").exists() {
        dotenvy::from_filename(".env.local")?;
    }
    let keys = env::var("CEREBRAS_API_KEYS")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| env::var("CEREBRAS_API_KEY").ok())
        .unwrap_or_default();
    let key = keys
        .split(',')
        .map(str::trim)
        .find(|k| !k.is_empty())
        .ok_or("NO KEYS")?;
    let base = env::var("CEREBRAS_BASE_URL").unwrap_or_default();
    let base = if base.is_empty() {
        "https://api.cerebras.ai"
    } else {
        &base
    };
    let url = format!(
        "{}/v1/chat/completions",
        base.trim_end_matches('/').trim_end_matches("/v1")
    );
    let model = env::var("CEREBRAS_MODEL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "gemma-4-31b".into());
    println!(
        "Keys: {} Model: {model} Base: {base}",
        keys.split(',').filter(|k| !k.trim().is_empty()).count()
    );
    let image = match fs::read("public/test-pattern.png") {
        Ok(bytes) => Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes))),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let requests: Vec<Value> =
        serde_json::from_str(include_str!("../../fixtures/verification-requests.json"))?;
    for (label, mut body) in [
        "text",
        "image-passthrough",
        "structured-grounding (effort none)",
        "coach-style structured (effort none)",
        "reasoning none (json)",
    ]
    .into_iter()
    .zip(requests)
    {
        body["model"] = model.as_str().into();
        if let Some(slot) = body.pointer_mut("/messages/0/content/1/image_url/url") {
            let Some(uri) = &image else { continue };
            *slot = uri.as_str().into();
        }
        let start = Instant::now();
        match ureq::post(&url)
            .header("Authorization", &format!("Bearer {key}"))
            .send_json(body)
            .and_then(|mut r| r.body_mut().read_json::<Value>())
        {
            Ok(data) => {
                println!(
                    "{label}: OK ({}ms) content: {}",
                    start.elapsed().as_millis(),
                    data["choices"][0]["message"]["content"]
                );
                match label {
                    "text" => {
                        if let (Some(tokens), Some(time)) = (
                            data["usage"]["total_tokens"].as_f64(),
                            data["time_info"]["total_time"].as_f64(),
                        ) {
                            println!("tps: {:.0}", tokens / time);
                        }
                    }
                    "image-passthrough" => {
                        println!("image_tokens: {}", data["usage"]["image_tokens"])
                    }
                    "structured-grounding (effort none)" => {
                        println!("time_info_total: {}", data["time_info"]["total_time"])
                    }
                    _ => (),
                }
            }
            Err(e) => println!("{label}: FAIL {e}"),
        }
    }
    Ok(())
}
