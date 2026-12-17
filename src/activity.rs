//! What a box's agent is doing, and whether its power state is fresh enough to trust
//! (`C/AgentActivity.swift`, `C/BoxPowerStatus.swift`).

use crate::model::Sandbox;
use serde_json::Value;

/// Complete runtime syncs arrive every 60 seconds and activity reports every 15; older than
/// this and the client says so rather than showing a stale state.
pub const MAXIMUM_REPORT_AGE: f64 = 120.0;

/// Seconds since the Unix epoch, now.
pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// The next time a report can cross the freshness window, in wall-clock seconds.
pub fn next_report_boundary(b: &Sandbox, now: f64) -> f64 {
    [b.runtime.state_reported_at.as_deref(), b.runtime.agent_status.as_ref().and_then(|s| s["observedAt"].as_str())]
        .into_iter()
        .flatten()
        .filter_map(parse_server_date)
        // Reports remain current through the end of the window.
        .flat_map(|at| [at - MAXIMUM_REPORT_AGE, at + MAXIMUM_REPORT_AGE + 0.001])
        .filter(|at| *at > now)
        .fold(f64::INFINITY, f64::min)
}

/// Whether the box's reported power state is current (`BoxPowerStatus`).
#[derive(Clone, Debug, PartialEq)]
pub struct Power {
    pub current: bool,
    pub running: bool,
    pub label: String,
    pub message: String,
}

impl Power {
    pub fn of(b: &Sandbox, reachable: bool, now: f64) -> Power {
        let reason = if !reachable {
            Some("The connection or task list is out of date")
        } else if let Some(reported) = b.runtime.state_reported_at.as_deref().filter(|_| !b.archived_or_deleted()) {
            match parse_server_date(reported) {
                Some(t) if (now - t).abs() <= MAXIMUM_REPORT_AGE => None,
                _ => Some("The pool has not confirmed this task’s power state recently"),
            }
        } else {
            // Older servers omit the timestamp: keep their state while the list is healthy.
            None
        };
        let status = b.status();
        Power {
            current: reason.is_none(),
            running: reason.is_none() && b.is_running(),
            label: if reason.is_none() { status.clone() } else { "Status unknown".to_string() },
            message: reason.map(|r| format!("{r}. Last reported: {}.", status.to_lowercase())).unwrap_or_default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityState {
    Working,
    Idle,
    Finished,
    Approval,
    Question,
    SignIn,
    Blocked,
    Failed,
    Unavailable,
    Inactive,
}

/// What the agent reports it is doing (`AgentActivity`).
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub state: ActivityState,
    pub label: String,
    pub message: String,
    pub approvals: usize,
}

impl Activity {
    pub fn needs_you(&self) -> bool {
        use ActivityState::*;
        matches!(self.state, Approval | Question | SignIn | Blocked | Failed)
    }

    pub fn is_working(&self) -> bool {
        self.state == ActivityState::Working
    }

    pub fn of(b: &Sandbox, pending_requests: usize, reachable: bool, now: f64) -> Activity {
        let make = |state, label: &str, message: String| Activity {
            state,
            label: label.to_string(),
            message,
            approvals: pending_requests,
        };
        if !reachable {
            return make(ActivityState::Unavailable, "Status unavailable", "Connection interrupted".into());
        }
        if pending_requests > 0 {
            return make(ActivityState::Approval, "Needs approval", String::new());
        }
        if !b.is_running() {
            return make(ActivityState::Inactive, &b.status(), String::new());
        }
        let power = Power::of(b, true, now);
        if !power.current {
            return make(ActivityState::Unavailable, &power.label, power.message);
        }
        // Read in place: a report can be large, and every row of the sidebar asks.
        static NULL: Value = Value::Null;
        let status = b.runtime.agent_status.as_ref().unwrap_or(&NULL);
        if let Some(observed) = status.get("observedAt").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            match parse_server_date(observed) {
                Some(t) if (now - t).abs() <= MAXIMUM_REPORT_AGE => {}
                _ => {
                    return make(
                        ActivityState::Unavailable,
                        "Status unavailable",
                        "Activity report is out of date".into(),
                    );
                }
            }
        }
        let session = primary_session(status);
        let str_at = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let process = session.map(|s| str_at(s, "execStatus")).unwrap_or_default();
        let report = session.and_then(|s| s.get("programStatus")).unwrap_or(&NULL);
        let reported = str_at(report, "state");
        let completed =
            matches!(reported.as_str(), "done" | "error") && matches!(process.as_str(), "exited" | "failed");
        let session_observed = session.and_then(|s| s.get("observedAt")).is_some_and(|v| !v.is_null());
        if b.project_program.is_none()
            && !((process.is_empty() || process == "running" || completed) && !session_observed)
        {
            return make(ActivityState::Unavailable, "Activity unavailable", "Terminal is not running".into());
        }
        let kind = str_at(report, "kind");
        let (state_report, kind_report) = b
            .project_program
            .as_ref()
            .map_or((reported.as_str(), kind.as_str()), |p| (p.state.as_str(), p.kind.as_deref().unwrap_or("")));
        let message = if state_report == reported && kind_report == kind {
            clean_text(&str_at(report, "msg"), 240)
        } else {
            String::new()
        };
        use ActivityState::*;
        let (state, label) = match state_report {
            "working" => (Working, "Working"),
            "idle" => (Idle, "Idle"),
            "done" => (Finished, "Finished"),
            "error" => (Failed, "Agent failed"),
            "blocked" => match kind_report {
                "permission" => (Approval, "Needs approval"),
                "question" => (Question, "Needs an answer"),
                "auth" => (SignIn, "Needs sign-in"),
                _ => (Blocked, "Needs input"),
            },
            _ => (Unavailable, "Activity unavailable"),
        };
        make(state, label, message)
    }
}

/// The latest-started primary session in an agent status report.
pub fn primary_session(status: &Value) -> Option<&Value> {
    let sessions = status.get("sessions")?.as_array()?;
    let mut best: Option<(f64, &Value)> = None;
    for s in sessions.iter().filter(|s| s.get("primary") == Some(&Value::Bool(true))) {
        let t = s.get("startedAt").and_then(Value::as_str).and_then(parse_server_date).unwrap_or(f64::MIN);
        if best.is_none_or(|(bt, _)| t > bt) {
            best = Some((t, s));
        }
    }
    best.map(|(_, s)| s)
}

/// Text from a report, without control or format characters, trimmed and capped.
pub fn clean_text(s: &str, limit: usize) -> String {
    let filtered: String = s.chars().filter(|c| !c.is_control() && !is_format(*c)).collect();
    filtered.trim().chars().take(limit).collect()
}

fn is_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}' // Arabic letter mark (bidi)
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}' // line and paragraph separators, bidi embeddings and overrides
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}' // bidi isolates and the deprecated format controls
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}' // interlinear annotation
            | '\u{E0000}'..='\u{E007F}' // tag characters
    )
}

/// An RFC 3339 timestamp (`2026-11-17T12:00:00.123Z`, or with an offset) as epoch seconds.
pub fn parse_server_date(s: &str) -> Option<f64> {
    let s = s.trim();
    let b = s.as_bytes();
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't' | b' ')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, se) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let mut i = 19;
    let mut frac = 0.0;
    if b.get(i) == Some(&b'.') {
        let start = i + 1;
        i = start;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        frac = format!("0.{}", s.get(start..i)?).parse().ok()?;
    }
    let offset = match b.get(i)? {
        b'Z' | b'z' if i + 1 == b.len() => 0,
        c @ (b'+' | b'-') if b.len() == i + 6 && b[i + 3] == b':' => {
            let m = num(i + 1..i + 3)? * 3600 + num(i + 4..i + 6)? * 60;
            if *c == b'+' { m } else { -m }
        }
        _ => return None,
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + h * 3600 + mi * 60 + se - offset) as f64 + frac)
}

#[cfg(test)]
mod tests {
    #[test]
    fn clean_text_drops_every_bidi_isolate_and_tag_character() {
        for c in ['\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}', '\u{061C}', '\u{2028}', '\u{E0041}', '\u{FFFA}'] {
            assert_eq!(clean_text(&format!("a{c}b"), 10), "ab", "U+{:04X}", c as u32);
        }
        assert_eq!(clean_text("plain «text» é", 20), "plain «text» é", "ordinary text is kept");
    }

    use super::*;

    fn boxed(json: &str) -> Sandbox {
        serde_json::from_str(json).unwrap()
    }

    const NOW: f64 = 1_795_000_000.0; // 2026-11-18T11:06:40Z

    fn at(offset: f64) -> String {
        // NOW + offset as RFC 3339, to the second.
        let t = (NOW + offset) as i64;
        let days = t.div_euclid(86_400);
        let secs = t.rem_euclid(86_400);
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3600, secs % 3600 / 60, secs % 60)
    }

    #[test]
    fn dates_parse_with_fractions_and_offsets() {
        assert_eq!(parse_server_date("1970-01-01T00:00:00Z"), Some(0.0));
        assert_eq!(parse_server_date("2026-11-18T11:06:40Z"), Some(NOW));
        assert_eq!(parse_server_date("2026-11-18T12:06:40.5+01:00"), Some(NOW + 0.5));
        assert_eq!(parse_server_date("2000-02-29T00:00:00Z"), Some(951_782_400.0));
        assert_eq!(parse_server_date("yesterday"), None);
        assert_eq!(parse_server_date(&at(-30.0)), Some(NOW - 30.0));
    }

    fn running(agent: &str) -> Sandbox {
        boxed(&format!(
            r#"{{"id":"b","runtime":{{"state":"ready","runtimeState":"running","stateReportedAt":"{}","agentStatus":{agent}}}}}"#,
            at(-10.0)
        ))
    }

    fn session(state: &str, kind: &str) -> String {
        format!(
            r#"{{"observedAt":"{}","sessions":[{{"primary":true,"startedAt":"{}","execStatus":"running","programStatus":{{"state":"{state}","kind":"{kind}","msg":" Edit\u0007 files "}}}}]}}"#,
            at(-5.0),
            at(-600.0)
        )
    }

    #[test]
    fn activity_reads_the_primary_session() {
        let a = Activity::of(&running(&session("working", "")), 0, true, NOW);
        assert_eq!((a.state, a.label.as_str(), a.message.as_str()), (ActivityState::Working, "Working", "Edit files"));
        assert!(a.is_working() && !a.needs_you());
        for (kind, state, label) in [
            ("permission", ActivityState::Approval, "Needs approval"),
            ("question", ActivityState::Question, "Needs an answer"),
            ("auth", ActivityState::SignIn, "Needs sign-in"),
            ("other", ActivityState::Blocked, "Needs input"),
        ] {
            let a = Activity::of(&running(&session("blocked", kind)), 0, true, NOW);
            assert_eq!((a.state, a.label.as_str()), (state, label));
            assert!(a.needs_you());
        }
        assert_eq!(Activity::of(&running(&session("idle", "")), 0, true, NOW).state, ActivityState::Idle);
    }

    #[test]
    fn activity_says_when_it_cannot_be_trusted() {
        let a = Activity::of(&running(&session("working", "")), 0, false, NOW);
        assert_eq!((a.state, a.label.as_str()), (ActivityState::Unavailable, "Status unavailable"));
        let a = Activity::of(&running(&session("working", "")), 2, true, NOW);
        assert_eq!((a.state, a.approvals), (ActivityState::Approval, 2));
        let a = Activity::of(&running(&session("working", "")), 0, true, NOW + 600.0);
        assert_eq!(a.state, ActivityState::Unavailable, "a stale power report is not current");
        let stopped = boxed(r#"{"id":"b","runtime":{"state":"ready","runtimeState":"stopped"}}"#);
        let a = Activity::of(&stopped, 0, true, NOW);
        assert_eq!((a.state, a.label.as_str()), (ActivityState::Inactive, "Stopped"));
        let p = Power::of(&running("null"), true, NOW + 600.0);
        assert!(!p.current && p.label == "Status unknown" && p.message.ends_with("Last reported: running."));
    }
}
