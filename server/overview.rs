use serde_json::{Value, json};

pub(super) fn request(model: &str, input: &Value) -> Option<Value> {
    let p: Value = serde_json::from_str(include_str!("../prompts/overview.json")).ok()?;
    let schema: Value = serde_json::from_str(include_str!("../schemas/overview.json")).ok()?;
    let profile = &input["profile"];
    let goal = input["goal"]
        .as_str()
        .filter(|v| !v.is_empty())
        .or_else(|| profile["title"].as_str())?;
    let score = if profile["scored"].as_bool()? {
        p["scored"].as_str()?.replace(
            "{label}",
            profile["scoreLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("quality"),
        )
    } else {
        p["unscored"].as_str()?.to_owned()
    };
    let system = [
        p["system"].as_str()?,
        goal,
        p["afterGoal"].as_str()?,
        &score,
        p["afterScore"].as_str()?,
        profile["summaryLabel"].as_str()?,
        p["afterHeading"].as_str()?,
    ]
    .concat();
    let labels = input["regions"]
        .as_array()?
        .iter()
        .map(|v| v["label"].as_str())
        .collect::<Option<Vec<_>>>()?
        .join(", ");
    let user = p["user"].as_str()?.replace(
        "{items}",
        if labels.is_empty() {
            "(none detected)"
        } else {
            &labels
        },
    );
    Some(
        json!({"model":model,"max_completion_tokens":1200,"temperature":0.2,"top_p":1,"reasoning_effort":input["effort"].as_str()?,"response_format":schema,"messages":[{"role":"system","content":system},{"role":"user","content":[{"type":"text","text":user},{"type":"image_url","image_url":{"url":input["image"].as_str()?}}]}]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overview_uses_goal_score_label_and_regions() {
        let mut input = json!({"profile":{"title":"Fallback","scored":false,"summaryLabel":"Notes"},"goal":"","regions":[],"image":"scene","effort":"low"});
        let body = request("fixture", &input).unwrap();
        let system = body["messages"][0]["content"].as_str().unwrap();
        assert!(system.contains("Fallback") && system.contains("always 0."));
        assert!(
            body["messages"][1]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("(none detected)")
        );
        input["profile"]["scored"] = json!(true);
        input["profile"]["scoreLabel"] = json!("Fit");
        input["goal"] = json!("inspect");
        input["regions"] = json!([{"label":"wheel"}]);
        let body = request("fixture", &input).unwrap();
        assert!(
            body["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("overall Fit score")
        );
        assert!(
            body["messages"][1]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("wheel")
        );
    }
}
