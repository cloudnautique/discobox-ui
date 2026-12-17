//! The chat lane's demo (Act 6): a manager's conversation, served from the same recording the
//! replay tests use (`tests/fixtures/act6/chat/`), so `--demo`, the scenes and CI show what a real
//! agent sent. Any box answers with it for now; the lane picks which.
//!
//! The recording's times start at 2000-01-01, so the demo moves them to end two minutes before
//! it first reads, like the rest of the demo's times, which count back from now. It moves them by
//! whole seconds, so what shared a second still does.

use serde_json::Value;

use super::{DemoClient, Inner};
use crate::client::replay::{DEMO_CHAT, Recording, ReplayClient};
use crate::client::{Request, Result};

impl DemoClient {
    pub(super) fn chat(inner: &mut Inner, request: &Request) -> Result<Vec<u8>> {
        let replay =
            inner.chat.get_or_insert_with(|| ReplayClient::new(recent(DEMO_CHAT, chrono::Utc::now().timestamp())));
        replay.answer(request)
    }
}

/// How long before `now` the recording ends.
const ENDED_AGO: i64 = 120;

/// `text`'s recording with every time moved so that its last one is `ENDED_AGO` before `now`.
pub(super) fn recent(text: &str, now: i64) -> Recording {
    let mut file: Value = serde_json::from_str(text).expect("the demo's recording is JSON");
    let mut last = None;
    visit(&mut file, &mut |at| last = last.max(Some(at.timestamp())));
    let by = last.map_or(0, |last| now - ENDED_AGO - last);
    visit(&mut file, &mut |at| *at += chrono::Duration::seconds(by));
    Recording::parse(&file.to_string()).expect("the demo's recording parses")
}

/// Calls `f` on every time in `value` (a string that parses as RFC 3339), and writes back what
/// it leaves.
fn visit(value: &mut Value, f: &mut impl FnMut(&mut chrono::DateTime<chrono::Utc>)) {
    match value {
        Value::String(text) => {
            if let Ok(at) = chrono::DateTime::parse_from_rfc3339(text) {
                let mut at = at.to_utc();
                f(&mut at);
                *text = at.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| visit(v, f)),
        Value::Object(map) => map.values_mut().for_each(|v| visit(v, f)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_conversation_ends_just_before_now_in_the_recorded_order() {
        let now = 1_800_000_000;
        let recorded = Recording::parse(DEMO_CHAT).unwrap();
        let moved = recent(DEMO_CHAT, now);
        let second =
            |h: &Value| chrono::DateTime::parse_from_rfc3339(h["createdAt"].as_str().unwrap()).unwrap().timestamp();
        let last = moved.hooks().iter().map(second).max().unwrap();
        assert!((now - ENDED_AGO - 60..=now - ENDED_AGO).contains(&last), "ends just before now: {last}");
        let ids = |r: &Recording| r.hooks().iter().map(|h| h["id"].clone()).collect::<Vec<_>>();
        assert_eq!(ids(&moved), ids(&recorded), "the same records in the same order");
        let gaps = |r: &Recording| r.hooks().iter().map(second).map(|s| s - second(&r.hooks()[0])).collect::<Vec<_>>();
        assert_eq!(gaps(&moved), gaps(&recorded), "whole seconds apart as recorded");
    }
}
