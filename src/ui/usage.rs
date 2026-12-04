use super::{icons, widgets};
use crate::app::State;
use crate::theme::{Palette, font};
use crate::usage::{Computer, Window, unix_now};
#[cfg(test)]
use rune::icon;
use rune::{El, Phase, ScrollSpec, col, el, row, text};

/// The Rust shelf, kept as the parity oracle for `psycho/usage/shelf.tsx` (`ui::parity`).
#[cfg(test)]
pub fn shelf(s: &State, p: &Palette) -> El {
    let expanded = s.prefs.harness_usage_expanded;
    let count = s.hosts.iter().filter(|h| h.connection.is_connected()).count();
    let heading = row()
        .key("toggle-harness-usage")
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .focusable(true)
        .role("button")
        .label("Harness usage")
        .on_press(State::toggle_usage)
        .child(icon(if expanded { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 10.0).color(p.text_secondary))
        .child(text("Harness usage").font(font::CAPTION_SEMIBOLD).color(p.text).truncate())
        .child(
            text(if count == 1 { "1 computer".into() } else { format!("{count} computers") })
                .font(font::CAPTION)
                .color(p.text_secondary)
                .truncate(),
        );
    let mut header = row().h(34.0).px(10.0).gap(5.0).center_y().child(heading);
    if expanded && s.usage.computers.values().any(|c| c.reading) {
        header = header.child(widgets::spinner(12.0, p));
    }
    header = header.child(widgets::button("usage-details", "Details…", false, p).on_press(|s: &mut State| {
        s.usage.show_details = true;
        if s.usage.computers.is_empty() {
            s.refresh_usage();
        }
    }));
    let mut result = col().key("harness-usage").w_full().child(widgets::hairline_h(p));
    if expanded {
        result = result.child(resize_handle(p));
    }
    result = result.child(header);
    if expanded {
        let mut cards = col().gap(6.0).px(10.0).pb(8.0);
        if s.usage.computers.is_empty() {
            cards = cards.child(
                text("Connect a computer to see harness usage.").font(font::CAPTION).color(p.text_secondary).wrap(),
            );
        }
        for computer in s.usage.computers.values() {
            cards = cards.child(computer_card(computer, false, p));
        }
        result = result.child(
            cards.max_h(s.prefs.harness_usage_shelf_height.clamp(120.0, 320.0) as f32).scroll(ScrollSpec::default()),
        );
    }
    result
}

/// The drag handle above the expanded shelf that sets `harnessUsageShelfHeight` (120 to 320).
/// The scripted shelf places it as the `usageResize` host node: drags stay in Rust.
pub(crate) fn resize_handle(p: &Palette) -> El {
    el().key("usage-resize")
        .h(6.0)
        .w_full()
        .center()
        .cursor(rune::Cursor::ResizeNs)
        .label("Resize harness usage")
        .help("Drag to resize harness usage")
        .on_drag(|s: &mut State, drag, _| match drag.phase {
            Phase::Down => s.usage.resize_origin = Some(s.prefs.harness_usage_shelf_height),
            Phase::Move => {
                if let Some(height) = s.usage.resize_origin {
                    s.prefs.harness_usage_shelf_height = (height - f64::from(drag.dy)).clamp(120.0, 320.0).round();
                }
            }
            Phase::Up => {
                s.usage.resize_origin = None;
                s.prefs_changed();
            }
        })
        .child(el().size(28.0, 3.0).radius(2.0).fill(p.border))
}

pub fn details(s: &State, p: &Palette) -> El {
    let close = |s: &mut State| s.usage.show_details = false;
    let mut content = col().gap(10.0);
    for computer in s.usage.computers.values() {
        content = content.child(computer_card(computer, true, p));
    }
    if s.usage.computers.is_empty() {
        content = content.child(text("No connected computers").font(font::CALLOUT).color(p.text_secondary));
    }
    content =
        content.child(widgets::button("usage-about", "About these readings", false, p).on_press(|s: &mut State| {
            s.usage.show_about = !s.usage.show_about;
        }));
    if s.usage.show_about {
        let mut about = col().gap(6.0)
            .child(text("Discobox checks for new quota recordings about every 20 seconds while usage is in focus and every minute while visible in the background. Readings stay separate for each computer and harness.")
                .font(font::CAPTION).color(p.text_secondary).wrap());
        for computer in s.usage.computers.values() {
            let notices: std::collections::BTreeSet<_> = computer.snapshot.notices.iter().collect();
            if !notices.is_empty() {
                about = about.child(text(computer.name.clone()).font(font::CAPTION_SEMIBOLD).color(p.text));
                for notice in notices {
                    about = about.child(text(notice.to_owned()).font(font::CAPTION).color(p.text_secondary).wrap());
                }
            }
        }
        content = content.child(about);
    }
    let footer = row()
        .w_full()
        .gap(8.0)
        .child(widgets::button("usage-refresh", "Refresh usage", false, p).on_press(State::refresh_usage))
        .child(el().grow(1.0))
        .child(widgets::button("usage-done", "Done", true, p).on_press(close));
    widgets::sheet(
        "harness-usage-details",
        550.0,
        widgets::confirmation(
            "Harness usage",
            &icons::GAUGE,
            None,
            content.max_h(430.0).scroll(ScrollSpec::default()),
            footer,
            p,
        ),
        p,
        close,
    )
}

fn computer_card(computer: &Computer, full: bool, p: &Palette) -> El {
    let mut card = col()
        .key(format!("quota-{}", computer.name))
        .w_full()
        .gap(7.0)
        .padding(8.0)
        .radius(6.0)
        .fill(p.surface)
        .child(text(computer.name.clone()).font(font::CAPTION_SEMIBOLD).color(p.text));
    if let Some(error) = &computer.error {
        card = card.child(text("Refresh delayed").font(font::CAPTION_SEMIBOLD).color(p.warning).help(error.clone()));
        if full {
            card = card.child(text(error.clone()).font(font::CAPTION).color(p.text_secondary).wrap());
        }
    }
    for reading in computer.snapshot.readings.values() {
        let age = reading_age(unix_now().saturating_sub(reading.timestamp).max(0), full);
        card = card.child(
            row()
                .gap(5.0)
                .center_y()
                .child(text(reading.name.clone()).font(font::CAPTION_SEMIBOLD).color(p.text).truncate())
                .child(el().grow(1.0))
                .child(text(age).font(font::CAPTION).color(p.text_secondary)),
        );
        for window in &reading.windows {
            card = card.child(quota(window, full, p));
        }
    }
    if computer.snapshot.readings.is_empty() {
        card = card.child(
            text(if computer.reading {
                "Loading usage…"
            } else if full {
                "No usage readings available"
            } else {
                "No usage readings yet."
            })
            .font(font::CAPTION)
            .color(p.text_secondary),
        );
    }
    card
}

fn quota(window: &Window, full: bool, p: &Palette) -> El {
    let title = if full { window.title.as_str() } else { short_title(&window.title) };
    let color = if window.used >= 90.0 { p.warning } else { p.accent };
    let track = row()
        .grow(1.0)
        .min_w(36.0)
        .h(4.0)
        .radius(2.0)
        .fill(p.border)
        .child(el().grow((window.used / 100.0) as f32).h_full().radius(2.0).fill(color))
        .child(el().grow((1.0 - window.used / 100.0) as f32));
    let mut item = row()
        .gap(8.0)
        .center_y()
        .child(
            text(title.to_string())
                .font(font::CAPTION)
                .color(p.text_secondary)
                .w(if full { 120.0 } else { 44.0 })
                .truncate(),
        )
        .child(track)
        .child(text(format!("{:.0}%", window.used)).font(font::MONO_CAPTION).color(p.text).w(38.0));
    if full {
        let (reset, help) = reset_labels(window.reset, unix_now());
        item = item.child(text(reset).font(font::CAPTION).color(p.text_secondary).w(120.0).help(help));
    }
    item
}

/// How old a reading is, `elapsed` seconds after it: "Last reading 2 d ago" on the shelf,
/// "Updated 3 min ago" or "Observed 1 hr ago" in the details sheet.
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

/// A quota window's title as the shelf shows it.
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

fn reset_labels(at: Option<i64>, now: i64) -> (String, String) {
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
