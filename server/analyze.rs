use super::*;
use futures_util::{StreamExt, stream};

fn preset(id: Option<&str>) -> Option<&'static Value> {
    static PRESETS: std::sync::LazyLock<Vec<Value>> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("../prompts/presets.json"))
            .expect("valid bundled presets")
    });
    let id = id?;
    PRESETS
        .iter()
        .find(|preset| preset["id"].as_str() == Some(id))
}

async fn stage(
    app: &Probe,
    path: &str,
    name: &str,
    input: Value,
    records: &Mutex<Vec<Value>>,
) -> Result<Value, StatusCode> {
    let mut reply = completions::run(app, path, input).await?;
    records.lock().unwrap().push(json!({"agent":name,"usage":reply["usage"],"timeInfo":reply["timeInfo"],"clientIndex":reply["clientIndex"]}));
    Ok(if path == "/internal/grounding" {
        reply["regions"].take()
    } else {
        reply["normalized"].take()
    })
}

pub(super) async fn handle(State(app): State<Arc<Probe>>, req: axum::extract::Request) -> Response {
    let headers = req.headers();
    if headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        != Some(&app.internal_token)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    public(State(app), req).await
}

pub(super) async fn public(State(app): State<Arc<Probe>>, req: axum::extract::Request) -> Response {
    let headers = req.headers();
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            headers
                .get("x-real-ip")
                .and_then(|v| v.to_str().ok())
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            headers
                .get("cf-connecting-ip")
                .and_then(|v| v.to_str().ok())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("unknown");
    let now = chrono::Utc::now().timestamp_millis() as u64;
    if let Some(end) = app.limit_window(&format!("analyze:{ip}"), now, 20, 60_000) {
        let mut response = (
            StatusCode::TOO_MANY_REQUESTS,
            Json(
                json!({"error":"Too many analysis requests; please wait a minute and try again."}),
            ),
        )
            .into_response();
        for (header, value) in [
            ("retry-after", (end - now).div_ceil(1000)),
            ("x-ratelimit-limit", 20),
            ("x-ratelimit-remaining", 0),
            ("x-ratelimit-reset", end.div_ceil(1000)),
        ] {
            response.headers_mut().insert(header, value.into());
        }
        return response;
    }
    let Ok(body) = axum::body::to_bytes(req.into_body(), 16 * 1024 * 1024).await else {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({"error":"Analysis request too large"})),
        )
            .into_response();
    };
    let input = match analyze_input::parse(&body) {
        Ok(input) => input,
        Err(error) => return error.into_response(),
    };
    let start = chrono::Utc::now().timestamp_millis();
    let Some(images) = input["images"].as_array().filter(|a| !a.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let primary = &images[0];
    let effort = if input["fast"] == true { "none" } else { "low" };
    let mut goal = input["goal"].as_str().unwrap_or("").trim();
    let mut warnings = Vec::new();
    let records = Mutex::new(Vec::new());
    let profile = if let Some(preset) = preset(input["presetId"].as_str()) {
        if goal.is_empty() {
            goal = preset["goal"].as_str().unwrap_or("")
        }
        preset["profile"].clone()
    } else {
        match stage(
            &app,
            "/internal/planner",
            "planner",
            json!({"goal":goal,"image":primary,"effort":effort}),
            &records,
        )
        .await
        {
            Ok(profile) => profile,
            Err(e) => {
                warnings.push(format!("Planner failed, using default profile: {e}"));
                json!({"title":if goal.is_empty(){"Visual guide"}else{goal},"targetDescription":if goal.is_empty(){"the main objects of interest in the image".to_owned()}else{format!("the things relevant to: {goal}")},"renderStyle":"dots","scored":false,"scoreLabel":"","sequence":false,"research":false,"summaryLabel":"Key observations"})
            }
        }
    };
    let detected = stage(
        &app,
        "/internal/grounding",
        "grounding",
        json!({"target":profile["targetDescription"],"images":images,"effort":effort}),
        &records,
    )
    .await;
    let regions = match detected {
        Ok(Value::Array(regions)) => regions,
        Err(e) => {
            warnings.push(format!("Grounding failed: {e}"));
            vec![]
        }
        _ => vec![],
    };
    let overview = stage(
        &app,
        "/internal/overview",
        "overview",
        json!({"profile":profile,"goal":goal,"regions":regions,"image":primary,"effort":effort}),
        &records,
    );
    let workers = (app.keys.len() * 2).clamp(4, 8);
    let work=stream::iter(regions.into_iter().enumerate()).map(|(i,region)|{
        let app=&app;let profile=&profile;let records=&records;
        async move {
            let label=region["label"].as_str().unwrap_or("");
            let research=if i<4 && profile["research"]==true{
                research::search(app,label,if goal.is_empty(){profile["title"].as_str().unwrap_or("")}else{goal}).await.unwrap_or_default()
            }else{Value::Null};
            let name=format!("coach:{}",region["id"].as_str().unwrap_or(""));
            let coach=stage(app,"/internal/coach",&name,json!({"region":region,"profile":profile,"images":images,"goal":goal,"researchContext":research["context"],"clientIndex":i%app.keys.len().max(1),"effort":effort}),records).await;
            let warning=coach.as_ref().err().map(|e|format!("Coaching failed for \"{label}\": {e}"));
            (i,json!({"region":region,"coach":coach.ok(),"citations":research["citations"].as_array().cloned().unwrap_or_default()}),warning)
        }
    }).buffer_unordered(workers).collect::<Vec<_>>();
    let (mut built, overview) = tokio::join!(work, overview);
    built.sort_by_key(|(i, _, _)| *i);
    let items: Vec<_> = built
        .into_iter()
        .map(|(_, item, warning)| {
            warnings.extend(warning);
            item
        })
        .collect();
    if let Err(e) = &overview {
        warnings.push(format!("Overview failed: {e}"))
    }
    finalize::finish(
        &app,
        json!({"profile":profile,"items":items,"records":records.into_inner().unwrap(),"startedAt":start,"warnings":warnings,"overview":overview.ok(),"presetId":input["presetId"]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_all_frontend_presets_and_leaves_unknown_goals_to_planner() {
        for (id, title) in [
            ("posture", "Form check"),
            ("fridge", "Nutrition scan"),
            ("construction", "Assembly guide"),
            ("gym", "Equipment guide"),
        ] {
            let preset = preset(Some(id)).unwrap();
            assert_eq!(preset["profile"]["title"], title);
            assert!(!preset["goal"].as_str().unwrap().is_empty());
        }
        assert!(preset(None).is_none());
        assert!(preset(Some("unknown")).is_none());
    }
}
