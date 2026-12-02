use serde_json::{Value, json};

pub(super) fn request(model: &str, input: &Value) -> Option<Value> {
    let prompt: Value = serde_json::from_str(include_str!("../prompts/coach.json")).ok()?;
    let schema: Value = serde_json::from_str(include_str!("../schemas/coach.json")).ok()?;
    let p = |key: &str| prompt[key].as_str();
    let profile = &input["profile"];
    let goal = input["goal"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| profile["title"].as_str())?;
    let score = if profile["scored"].as_bool()? {
        p("scored")?.replace(
            "{label}",
            profile["scoreLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("quality"),
        )
    } else {
        p("unscored")?.into()
    };
    let sequence = profile["sequence"].as_bool()?;
    let system = [
        p("start")?,
        goal,
        p("afterGoal")?,
        if profile["research"].as_bool()? {
            ""
        } else {
            p("noResearch")?
        },
        p("afterResearch")?,
        &score,
        p("afterScore")?,
        p(if sequence { "orderOn" } else { "orderOff" })?,
        p("afterOrder")?,
        p(if sequence { "actionOn" } else { "actionOff" })?,
        p("end")?,
    ]
    .concat();
    let region = &input["region"];
    let mut user = format!(
        "Item: \"{}\" (id {}) located at box_2d {}{}",
        region["label"].as_str()?,
        region["id"].as_str()?,
        region["box_2d"],
        p("userEnd")?
    );
    if let Some(context) = input["researchContext"].as_str().filter(|s| !s.is_empty()) {
        user.push_str(p("researchPrefix")?);
        user.push_str(context);
    }
    let mut parts = vec![json!({"type":"text","text":user})];
    for image in input["images"].as_array()? {
        parts.push(json!({"type":"image_url","image_url":{"url":image.as_str()?}}));
    }
    Some(
        json!({"model":model,"messages":[{"role":"system","content":system},{"role":"user","content":parts}],"reasoning_effort":input["effort"].as_str()?,"max_completion_tokens":1600,"response_format":schema,"temperature":0.2,"top_p":1}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn carries_research_boxes_and_reference_images() {
        let input = json!({"profile":{"title":"setup","scored":true,"scoreLabel":"Fit","sequence":true,"research":true},"goal":"","region":{"label":"wheel","id":"a","box_2d":[1,2,3,4]},"images":["scene","manual"],"researchContext":"source excerpt","effort":"low"});
        let body = request("test", &input).unwrap();
        let parts = &body["messages"][1]["content"];
        assert!(parts[0]["text"].as_str().unwrap().contains("[1,2,3,4]"));
        assert!(
            parts[0]["text"]
                .as_str()
                .unwrap()
                .ends_with("source excerpt")
        );
        assert_eq!(parts[2]["image_url"]["url"], "manual");
        assert!(
            body["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("a Fit rating")
        );
    }
}
