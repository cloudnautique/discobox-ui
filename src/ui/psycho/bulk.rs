//! The sidebar's bulk bar: shown when two or more boxes are picked (⌘/Ctrl-click, ⇧-click or
//! Select All), with *Select All* and an *Actions…* menu whose items open the same confirmation
//! sheets as the box menu (the destroy sheet and its ledger for Archive). Drawn by
//! `psycho/shell/sidebar.tsx`; the menu is a Rust popup.

use super::BoxesAction;
use crate::app::{BoxRef, State};
use crate::features::boxes::Action as BoxAction;
use rune::{PopupItem, PopupMenu, Tx};
use serde::Serialize;

/// What the bar says and offers for the picked boxes.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BulkBar {
    /// How many boxes are picked and drawn.
    pub count: u32,
    /// Some action applies to every picked box.
    pub ready: bool,
    /// Key suffix of the controls (`ui::bound::suffix`): a press begun on a bar for other boxes
    /// can't land on this one.
    pub bind: String,
    /// *⌘-click or ⇧-click to select boxes. Bulk actions apply to one computer at a time.*
    pub hint: String,
}

/// The bulk actions every picked box allows, in menu order.
fn ready(s: &State, picked: &[BoxRef]) -> Vec<BoxAction> {
    BoxAction::BULK.into_iter().filter(|a| picked.iter().all(|t| s.can_box_action(t, *a))).collect()
}

pub fn model(s: &State) -> Option<BulkBar> {
    let picked = s.visible_box_selection();
    if picked.len() < 2 {
        return None;
    }
    let actions = ready(s, &picked);
    let mut parts: Vec<&str> = Vec::new();
    for t in &picked {
        parts.push(&t.host);
        parts.push(&t.id);
    }
    parts.extend(actions.iter().map(|a| a.id()));
    let modifier = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
    Some(BulkBar {
        count: picked.len() as u32,
        ready: !actions.is_empty(),
        bind: crate::ui::bound::suffix(&parts),
        hint: format!("{modifier}-click or ⇧-click to select tasks. Bulk actions apply to one computer at a time."),
    })
}

/// Opens *Actions…* under the bar: one item per action all picked boxes allow, each naming what
/// it will ask about. The sheet carries the exact boxes; nothing runs until it is confirmed.
pub fn apply(s: &mut State, action: BoxesAction, tx: Option<&mut Tx>) {
    match action {
        BoxesAction::SelectAll {} => s.select_all_boxes(),
        BoxesAction::BulkMenu {} => {
            let targets = s.visible_box_selection();
            if targets.len() < 2 {
                return;
            }
            let menu = ready(s, &targets)
                .into_iter()
                .fold(PopupMenu::new(), |m, a| m.item(PopupItem::new(a.id(), format!("{} Selected…", a.title()))));
            if let Some(tx) = tx {
                tx.popup_menu(menu, "bulk-actions", move |s: &mut State, picked, _| {
                    if let Some(action) = picked.and_then(BoxAction::parse) {
                        s.open_box_action(action, targets.clone());
                    }
                });
            }
        }
        _ => {}
    }
}
