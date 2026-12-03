//! The shared maintenance badges for box rows and the chooser.

use super::icons;
use crate::model::Sandbox;
use crate::theme::Palette;
use rune::{Color, El, Icon, icon, row};

pub fn indicators(b: &Sandbox, p: &Palette) -> Option<El> {
    let warning = b.running_warning().map(|warning| {
        icon(&icons::ALERT, 13.0)
            .color(p.warning)
            .role("image")
            .label("Running with a warning")
            .description(warning)
            .help(format!("Running with a warning: {warning}"))
    });
    let repair = b.repair_tooltip().map(|tooltip| {
        if b.needs_repair() {
            badge(&icons::REPAIR_FILLED, p.danger, "Needs repair", &tooltip)
        } else {
            badge(&icons::REPAIR, p.warning, "Repair in progress", &tooltip)
        }
        .key("box.maintenance.repair")
    });
    let upgrade = b
        .upgrade_tooltip()
        .map(|tooltip| badge(&icons::UPGRADE, p.accent, "Upgrade available", tooltip).key("box.maintenance.upgrade"));
    let mut badges = [warning, repair, upgrade].into_iter().flatten().peekable();
    badges.peek()?;
    Some(row().gap(7.0).center_y().children(badges))
}

fn badge(glyph: &'static Icon, color: Color, label: &'static str, tooltip: &str) -> El {
    icon(glyph, 13.0).color(color).role("image").label(label).description(tooltip).help(tooltip)
}
