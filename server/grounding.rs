use serde_json::{Value, json};

pub(super) fn request(model: &str, input: &Value) -> Option<Value> {
    let prompt: Value = serde_json::from_str(include_str!("../prompts/grounding.json")).ok()?;
    let schema: Value = serde_json::from_str(include_str!("../schemas/grounding.json")).ok()?;
    let system = prompt["system"]
        .as_str()?
        .replace("{target}", input["target"].as_str()?);
    let mut parts = vec![json!({"type":"text","text":prompt["instruction"]})];
    for image in input["images"].as_array()? {
        parts.push(json!({"type":"image_url","image_url":{"url":image.as_str()?}}));
    }
    Some(
        json!({"model":model,"max_completion_tokens":2200,"temperature":0,"top_p":1,"reasoning_effort":input["effort"].as_str()?,"response_format":schema,"messages":[{"role":"system","content":system},{"role":"user","content":parts}]}),
    )
}

pub(super) fn parse(text: &str) -> Option<Value> {
    if let Ok(v) = serde_json::from_str(text) {
        return Some(v);
    }
    let tail = &text[text.find('{')?..];
    if let Some(end) = tail.rfind('}')
        && let Ok(v) = serde_json::from_str(&tail[..=end])
    {
        return Some(v);
    }
    let (mut quote, mut escape) = (false, false);
    let mut stack = Vec::new();
    for c in tail.chars() {
        if quote {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                quote = false;
            }
        } else {
            match c {
                '"' => quote = true,
                '{' => stack.push('}'),
                '[' => stack.push(']'),
                '}' | ']' => {
                    stack.pop();
                }
                _ => {}
            }
        }
    }
    let mut repaired = if quote {
        format!("{tail}\"")
    } else {
        tail.trim_end().strip_suffix(',').unwrap_or(tail).to_owned()
    };
    repaired.extend(stack.into_iter().rev());
    serde_json::from_str(&repaired).ok()
}

pub(super) fn regions(text: &str) -> Option<Vec<Value>> {
    let data = parse(text)?;
    let mut regions = Vec::new();
    if data["regions"].is_null() {
        return Some(regions);
    }
    for (i, r) in data["regions"].as_array()?.iter().take(8).enumerate() {
        let label = |key: &str, default: String| match &r[key] {
            Value::Null => default,
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        let coords: [i32; 4] = std::array::from_fn(|j| {
            let v = &r["box_2d"][j];
            let n = v
                .as_f64()
                .or_else(|| v.as_str()?.trim().parse().ok())
                .or_else(|| v.as_bool().map(|b| if b { 1. } else { 0. }))
                .unwrap_or(0.);
            if n.is_finite() {
                n.round().clamp(0., 1000.) as i32
            } else {
                0
            }
        });
        regions.push(json!({"id":label("id",format!("item-{}",i+1)),"label":label("label",format!("Item {}",i+1)),"box_2d":coords}));
    }
    Some(regions)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grounding_request_preserves_target_and_image_order() {
        let req = request(
            "fixture",
            &json!({"target":"wheel $&", "images":["scene","manual"],"effort":"low"}),
        )
        .unwrap();
        assert!(
            req["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("Locate wheel $& in the image.")
        );
        let parts = &req["messages"][1]["content"];
        assert_eq!(parts[1]["image_url"]["url"], "scene");
        assert_eq!(parts[2]["image_url"]["url"], "manual");
        assert_eq!(
            req["response_format"]["json_schema"]["name"],
            "grounding_set"
        );
    }
    #[test]
    fn repairs_truncated_output_and_normalizes_boxes() {
        let v = regions(r#"model output: {"regions":[{"box_2d":["101.5",-3,2000,null]},"#).unwrap();
        assert_eq!(
            v,
            json!([{"id":"item-1","label":"Item 1","box_2d":[102,0,1000,0]}])
                .as_array()
                .unwrap()
                .clone()
        );
        assert!(regions("no json").is_none());
    }
}
