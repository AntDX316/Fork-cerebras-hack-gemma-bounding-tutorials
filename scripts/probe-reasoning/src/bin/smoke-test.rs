use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{env, error::Error, fs, time::Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let port = env::var("PORT").unwrap_or_else(|_| "3000".into());
    let url = format!("http://localhost:{port}/api/analyze");
    let image = format!(
        "data:image/png;base64,{}",
        STANDARD.encode(fs::read("public/test-pattern.png")?)
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    for (label, body) in [
        (
            "Planner path (freeform goal)",
            json!({"goal":"Identify each colored region and tell me what it is","images":[image]}),
        ),
        (
            "Preset path (gym)",
            json!({"presetId":"gym","images":[image]}),
        ),
    ] {
        let start = Instant::now();
        let mut response = agent.post(&url).send_json(body)?;
        let status = response.status();
        let data: Value = response.body_mut().read_json()?;
        println!("{label} (HTTP {status}, {}ms)", start.elapsed().as_millis());
        if !status.is_success() {
            println!("ERROR: {data}");
            continue;
        }
        println!(
            "profile: {} | render: {}",
            data["profile"]["title"], data["profile"]["renderStyle"]
        );
        let annotations = data["annotations"]
            .as_array()
            .ok_or("missing annotations array")?;
        for a in annotations {
            println!(
                "label: {} box: {} score: {}",
                a["label"], a["box_2d"], a["score"]
            );
        }
        let speed = &data["speed"];
        println!(
            "tps: {} wallMs: {} calls: {} keys: {}",
            speed["tokensPerSecond"],
            speed["wallClockMs"],
            speed.get("modelCalls").unwrap_or(&speed["parallelCalls"]),
            speed["keysUsed"]
        );
        if let Some(warnings) = data.get("warnings") {
            println!("warnings: {warnings}");
        }
    }
    Ok(())
}
