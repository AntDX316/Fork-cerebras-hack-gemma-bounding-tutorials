use serde_json::{Value, json};

pub(super) fn request(model: &str, input: &Value) -> Option<Value> {
    let prompt: Value = serde_json::from_str(include_str!("../prompts/planner.json")).ok()?;
    let schema: Value = serde_json::from_str(include_str!("../schemas/taskProfile.json")).ok()?;
    let goal = input["goal"].as_str().unwrap_or_default().trim();
    let user = if goal.is_empty() {
        prompt["withoutGoal"].as_str()?.to_owned()
    } else {
        prompt["withGoal"].as_str()?.replace("{goal}", goal)
    };
    Some(
        json!({"model": model, "temperature":0.2,"top_p":1,"reasoning_effort":input["effort"].as_str()?,
            "max_completion_tokens":1400,"response_format":schema,"messages":[
            {"role":"system","content":prompt["system"]},
            {"role":"user","content":[{"type":"text","text":user},{"type":"image_url","image_url":{"url":input["image"].as_str()?}}]}
        ]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supports_image_only_and_goal_requests() {
        let mut input = json!({"image":"data:image/png;base64,AA==","effort":"low"});
        let body = request("model", &input).unwrap();
        assert_eq!(
            body["response_format"]["json_schema"]["name"],
            "task_profile"
        );
        assert!(
            body["messages"][1]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("no text goal")
        );
        input["goal"] = json!("  inspect wheel  ");
        assert!(
            request("model", &input).unwrap()["messages"][1]["content"][0]["text"]
                .as_str()
                .unwrap()
                .starts_with("User goal: \"inspect wheel\".")
        );
    }
}
