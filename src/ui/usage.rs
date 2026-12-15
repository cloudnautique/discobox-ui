//! How a reading and a quota window's reset are worded (the Harnesses page and the panel's usage).

/// How old a reading is, `elapsed` seconds after it: "Last reading 2 d ago" in the panel,
/// "Updated 3 min ago" or "Observed 1 hr ago" on the Harnesses page.
pub(crate) fn reading_age(elapsed: i64, full: bool) -> String {
    if elapsed < 60 {
        return if full { "Updated just now".into() } else { "Last reading just now".into() };
    }
    let prefix = if !full {
        "Last reading"
    } else if elapsed / 60 > 15 {
        "Observed"
    } else {
        "Updated"
    };
    format!("{prefix} {} ago", abbreviated(elapsed))
}

/// A quota window's title as the panel shows it.
pub(crate) fn short_title(title: &str) -> &str {
    match title {
        "5-hour window" => "5h",
        "Weekly" => "Week",
        title => title,
    }
}

fn abbreviated(seconds: i64) -> String {
    if seconds >= 604_800 {
        format!("{} wk", seconds / 604_800)
    } else if seconds >= 86_400 {
        format!("{} d", seconds / 86_400)
    } else if seconds >= 3600 {
        format!("{} hr", seconds / 3600)
    } else {
        format!("{} min", seconds / 60)
    }
}

pub(crate) fn reset_labels(at: Option<i64>, now: i64) -> (String, String) {
    use chrono::{DateTime, Local};
    let Some(date) = at.and_then(|at| DateTime::from_timestamp(at, 0)).map(|d| d.with_timezone(&Local)) else {
        return ("Reset unknown".into(), "Reset time unavailable".into());
    };
    let help = format!("Resets {}", date.format("%A, %B %-d, %Y at %H:%M:%S %Z"));
    let remaining = date.timestamp().saturating_sub(now);
    let label = match remaining {
        ..=0 => "Awaiting update".into(),
        1..86400 => format!("Resets in {}", abbreviated(((remaining + 59) / 60) * 60)),
        _ => {
            let tomorrow =
                DateTime::from_timestamp(now, 0).and_then(|now| now.with_timezone(&Local).date_naive().succ_opt());
            if tomorrow == Some(date.date_naive()) {
                format!("Tomorrow {}", date.format("%H:%M"))
            } else {
                date.format("%a %H:%M").to_string()
            }
        }
    };
    (label, help)
}
