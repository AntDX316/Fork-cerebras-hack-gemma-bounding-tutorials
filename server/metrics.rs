use serde_json::{Value, json};
use std::collections::HashSet;

pub(super) fn report(records: &[Value], wall_ms: u64, key_count: u64) -> Value {
    let mut prompt = 0;
    let mut completion = 0;
    let mut total = 0;
    let mut keys = HashSet::new();
    let mut peak = 0_f64;
    let mut ttft = None::<f64>;
    let mut calls = Vec::with_capacity(records.len());
    for record in records {
        let usage = &record["usage"];
        let time = &record["timeInfo"];
        let generated = usage["completion_tokens"].as_u64().unwrap_or_default();
        let tokens = usage["total_tokens"].as_u64().unwrap_or_default();
        prompt += usage["prompt_tokens"].as_u64().unwrap_or_default();
        completion += generated;
        total += tokens;
        keys.insert(record["clientIndex"].as_u64());
        let seconds = |field: &str| time[field].as_f64().unwrap_or_default();
        if seconds("completion_time") > 0. {
            peak = peak.max(generated as f64 / seconds("completion_time"));
        }
        let delay = (seconds("queue_time") + seconds("prompt_time")) * 1000.;
        if delay > 0. {
            ttft = Some(ttft.map_or(delay, |previous| previous.min(delay)));
        }
        calls.push(json!({"agent":record["agent"],"totalTimeMs":(seconds("total_time")*1000.).round() as u64,"totalTokens":tokens}));
    }
    let rate = if wall_ms > 0 {
        completion as f64 / (wall_ms as f64 / 1000.)
    } else {
        0.
    };
    let peak = if peak > 0. { peak } else { rate };
    json!({"totalTokens":total,"promptTokens":prompt,"completionTokens":completion,
        "tokensPerSecond":rate.round() as u64,"peakTokensPerSecond":peak.round() as u64,
        "ttftMs":ttft.unwrap_or_default().round() as u64,"wallClockMs":wall_ms,
        "modelCalls":calls.len(),"keysUsed":if keys.is_empty(){key_count.max(1)}else{keys.len() as u64},"perCall":calls})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregates_calls_and_handles_missing_timings() {
        let a = json!({"agent":"planner","clientIndex":0,"usage":{"total_tokens":25,"prompt_tokens":15,"completion_tokens":10},"timeInfo":{"completion_time":0.05,"prompt_time":0.011,"total_time":0.061}});
        let r = report(&[a.clone(), a], 2000, 3);
        assert_eq!(
            r,
            json!({"totalTokens":50,"promptTokens":30,"completionTokens":20,"tokensPerSecond":10,"peakTokensPerSecond":200,"ttftMs":11,"wallClockMs":2000,"modelCalls":2,"keysUsed":1,"perCall":[{"agent":"planner","totalTimeMs":61,"totalTokens":25},{"agent":"planner","totalTimeMs":61,"totalTokens":25}]})
        );
        assert_eq!(report(&[], 0, 3)["keysUsed"], 3);
        assert_eq!(
            report(&[json!({"usage":{"completion_tokens":6}})], 500, 1)["peakTokensPerSecond"],
            12
        );
    }
}
