use super::*;

fn color(id: &str, scored: bool, score: f64) -> String {
    if !scored {
        let palette = [
            "#6366f1", "#06b6d4", "#ec4899", "#f59e0b", "#10b981", "#8b5cf6", "#ef4444", "#14b8a6",
        ];
        let hash = id
            .encode_utf16()
            .fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(c.into()));
        return palette[hash as usize % palette.len()].into();
    }
    let s = score.clamp(0., 10.) / 10.;
    let amber = [245., 158., 11.];
    let (a, b, t) = if s >= 0.5 {
        (amber, [34., 197., 94.], (s - 0.5) * 2.)
    } else {
        ([239., 68., 68.], amber, s * 2.)
    };
    let channel = |i: usize| (a[i] + (b[i] - a[i]) * t).round() as u8;
    format!("rgb({}, {}, {})", channel(0), channel(1), channel(2))
}

pub(super) fn build(item: &Value, profile: &Value) -> Option<Value> {
    let region = &item["region"];
    let coach = &item["coach"];
    let bbox = &region["box_2d"];
    let id = region["id"].as_str()?;
    let scored = profile["scored"].as_bool()?;
    let score = (coach["score"].as_f64().unwrap_or_default() * 10. + 0.5).floor() / 10.;
    let manual = coach["manualRef"]
        .as_array()
        .filter(|a| a.iter().any(|v| v.as_f64().unwrap_or_default() != 0.));
    Some(json!({
        "id":id, "label":region["label"], "box_2d":bbox,
        "point":{"x":(bbox[1].as_f64()?+bbox[3].as_f64()?)/2.,"y":(bbox[0].as_f64()?+bbox[2].as_f64()?)/2.},
        "render":if profile["renderStyle"]=="dots" {"dot"} else {"region"},
        "score":score,"scored":scored,"color":color(id,scored,score),
        "whatGood":coach["whatGood"].as_array().cloned().unwrap_or_default(),
        "facts":coach["facts"].as_array().cloned().unwrap_or_default(),
        "fix":coach["fix"].as_str().unwrap_or_default(),"stepOrder":coach.get("stepOrder").filter(|v| v.is_number()).cloned().unwrap_or(json!(0)),
        "stepAction":coach["stepAction"].as_str().unwrap_or_default(),"manualRef":manual,"citations":item["citations"]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builds_overlay_and_handles_missing_coach() {
        let mut item = json!({"region":{"id":"a","label":"wheel","box_2d":[10,20,40,51]},"citations":[{"url":"source"}]});
        let profile = json!({"scored":true,"renderStyle":"dots"});
        let a = build(&item, &profile).unwrap();
        assert_eq!(a["point"], json!({"x":35.5,"y":25.0}));
        assert_eq!(a["color"], "rgb(239, 68, 68)");
        assert_eq!(a["render"], "dot");
        assert!(a["manualRef"].is_null());
        item["coach"] = json!({"score":4.98,"manualRef":[1,2,3,4],"stepOrder":2});
        let a = build(&item, &profile).unwrap();
        assert_eq!(a["color"], "rgb(245, 158, 11)");
        assert_eq!(a["manualRef"], json!([1, 2, 3, 4]));
        assert_eq!(a["citations"], item["citations"]);
        assert_eq!(color("a", false, 0.), "#06b6d4");
    }
}
