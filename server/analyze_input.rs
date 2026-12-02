use super::*;

fn type_error(expected: &str, value: Option<&Value>) -> String {
    let received = match value {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    };
    format!("Invalid input: expected {expected}, received {received}")
}

fn image_uri(image: &str) -> bool {
    let Some((mime, data)) = image.split_once(";base64,") else {
        return false;
    };
    matches!(
        mime,
        "data:image/png" | "data:image/jpg" | "data:image/jpeg" | "data:image/webp"
    ) && !data.is_empty()
        && data
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

pub(super) fn parse(body: &[u8]) -> Result<Value, (StatusCode, Json<Value>)> {
    let invalid = |details| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"Invalid request","details":details})),
        )
    };
    let input: Value = serde_json::from_slice(body).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"Invalid JSON body"})),
        )
    })?;
    if !input.is_object() {
        return Err(invalid(
            json!({"formErrors":[type_error("object",Some(&input))],"fieldErrors":{}}),
        ));
    }
    let mut errors = serde_json::Map::new();
    for (field, max) in [("goal", 2000), ("presetId", 64)] {
        if let Some(v) = input.get(field) {
            match v.as_str() {
                None => {
                    errors.insert(field.into(), json!([type_error("string", Some(v))]));
                }
                Some(s) if s.encode_utf16().count() > max => {
                    errors.insert(
                        field.into(),
                        json!([format!(
                            "Too big: expected string to have <={max} characters"
                        )]),
                    );
                }
                _ => {}
            }
        }
    }
    let mut image_errors = Vec::new();
    let mut size = 0;
    if let Some(images) = input["images"].as_array() {
        for v in images {
            match v.as_str() {
                None => image_errors.push(type_error("string", Some(v))),
                Some(s) => {
                    size += s.len();
                    if !image_uri(s) {
                        image_errors.push("Image must be a base64 data URI".into())
                    }
                }
            }
        }
        if images.is_empty() {
            image_errors.push("Too small: expected array to have >=1 items".into())
        }
        if images.len() > 5 {
            image_errors.push("Too big: expected array to have <=5 items".into())
        }
    } else {
        image_errors.push(type_error("array", input.get("images")))
    }
    if !image_errors.is_empty() {
        errors.insert("images".into(), json!(image_errors));
    }
    if let Some(v) = input.get("fast").filter(|v| !v.is_boolean()) {
        errors.insert("fast".into(), json!([type_error("boolean", Some(v))]));
    }
    if !errors.is_empty() {
        return Err(invalid(json!({"formErrors":[],"fieldErrors":errors})));
    }
    if size > 12_000_000 {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({"error":"Images too large; please use smaller / fewer images."})),
        ));
    }
    Ok(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_images_and_utf16_limits() {
        let valid = "data:image/jpeg;base64,AA==";
        assert!(
            parse(
                json!({"images":[valid],"goal":"🌷".repeat(1000)})
                    .to_string()
                    .as_bytes()
            )
            .is_ok()
        );
        let (_, Json(err)) = parse(
            json!({"images":["https://example.com",null],"goal":"🌷".repeat(1001),"fast":"yes"})
                .to_string()
                .as_bytes(),
        )
        .unwrap_err();
        assert_eq!(
            err["details"]["fieldErrors"]["images"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(err["details"]["fieldErrors"]["goal"].is_array());
        assert!(err["details"]["fieldErrors"]["fast"].is_array());
        assert_eq!(parse(b"{").unwrap_err().1.0["error"], "Invalid JSON body");
    }
}
