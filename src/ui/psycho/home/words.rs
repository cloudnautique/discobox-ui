//! The sentences Home says: the briefing, and how long ago.

use super::*;

pub fn greeting(hour: u32) -> &'static str {
    match hour {
        0..=11 => "Good morning.",
        12..=17 => "Good afternoon.",
        _ => "Good evening.",
    }
}

pub(super) fn run(text: impl Into<String>, strong: bool) -> BriefingRun {
    BriefingRun { text: text.into(), strong }
}

pub(super) fn waiting_sentence(waiting: usize) -> Vec<BriefingRun> {
    match waiting {
        0 => vec![run(" Nothing needs you.", false)],
        1 => vec![run(" ", false), run("One thing", true), run(" is waiting on you.", false)],
        n => vec![run(" ", false), run(format!("{n} things"), true), run(" are waiting on you.", false)],
    }
}

/// The briefing, from fixed templates: who did what since yesterday (`done` workers finished,
/// `reports` written), then what is waiting on you.
pub fn briefing(state: &str, who: &str, done: usize, reports: usize, waiting: usize) -> Vec<BriefingRun> {
    match state {
        "firstRun" => vec![run("Let\u{2019}s set up your first manager.", true)],
        "noHarness" => vec![run("A harness needs setting up", true), run(" before your managers can work.", false)],
        "ready" => {
            let mut out = Vec::new();
            if done == 0 && reports == 0 {
                out.push(run("All quiet since yesterday.", false));
                if waiting == 0 {
                    return out;
                }
            } else {
                let mut did = Vec::new();
                if done > 0 {
                    did.push(format!("finished {}", plural(done, "task", "tasks")));
                }
                if reports > 0 {
                    did.push(format!("wrote {}", plural(reports, "report", "reports")));
                }
                out.push(run(who, true));
                out.push(run(format!(" {}.", did.join(" and ")), false));
            }
            out.extend(waiting_sentence(waiting));
            out
        }
        _ => Vec::new(),
    }
}

/// *2 min*, *3 hr*, *1 day*: the feed's short form of `ago`.
pub fn short_ago(seconds: i64) -> String {
    match seconds {
        ..=59 => "now".into(),
        60..=3_599 => format!("{} min", seconds / 60),
        3_600..=86_399 => format!("{} hr", seconds / 3_600),
        86_400..=172_799 => "1 day".into(),
        _ => format!("{} days", seconds / 86_400),
    }
}

pub(super) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
