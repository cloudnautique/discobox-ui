//! The panel (docs/design/new-shell/SPEC.md §3): one per window, about the open workspace. Tucked
//! it is the pill bar in the header; open it floats over the terminal where it was dropped, or docks as a
//! column beside it. Drawn by `psycho/panel/panel.tsx`; `src/ui/workspace.rs` places it.

use super::managers::{self, WorkerRow};
use super::shell::Need;
use super::usage::Number;
use crate::app::BoxRef;
use crate::app::{Host, State};
use crate::features::managers::Tree;
use crate::features::shell::PanelTab;
use crate::features::usage::card;
use crate::model::Sandbox;
use rune::Tx;
use serde::{Deserialize, Serialize};

/// The panel's width, floating or docked.
pub const WIDTH: f32 = 372.0;

/// One quota window of the harness's usage.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/panel.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UsageRow {
    /// `5h`, `Week`.
    pub title: String,
    /// Used, from 0 to 1.
    #[cfg_attr(test, ts(type = "number"))]
    pub used: Number,
    /// `78% · Resets in 3 hr`.
    pub text: String,
    pub hot: bool,
}

/// What the workspace's harness has used: the pill's line and the panel's section.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/panel.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UsageLine {
    /// *Claude 78% · 5h / 64% wk*, *Claude · no usage reported*, or *No harness*.
    pub pill: String,
    /// The pill when the header is narrow: just the numbers, *78% / 64%*.
    pub short: String,
    /// The session window is at 75% or more.
    pub hot: bool,
    /// The section's title: *<Agent> usage*.
    pub title: String,
    /// What the section says when it has no rows: *<Agent> reports no usage Discobox can read.*
    /// or *No harness.*
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty: Option<String>,
    pub rows: Vec<UsageRow>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/panel.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PanelModel {
    /// Docked as a column; otherwise floating.
    pub docked: bool,
    /// How tall a floating one's sections get before they scroll, so it stays inside its area.
    pub max_height: u32,
    pub tab: PanelTab,
    /// The shortcut that opens and tucks it, as this platform writes it.
    pub shortcut: String,
    pub name: String,
    /// *Manager*, *Worker*: the label of the box switcher; none for a box with no manager.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub switch: Option<String>,
    pub manager: bool,
    pub needs: Vec<Need>,
    /// Requests couldn't be listed: *Nothing needs you* would be a guess.
    pub needs_unreadable: bool,
    /// Not asked yet, or the answer hasn't come.
    pub needs_unread: bool,
    pub workers: Vec<WorkerRow>,
    /// A manager's wakes, soonest first, and what it wrote lately.
    pub jobs: Vec<managers::JobRow>,
    /// Why the wakes couldn't be read: *No jobs yet* would be a guess.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jobs_error: Option<String>,
    pub activity: Vec<managers::ActivityLine>,
    /// The box's facts, as the separate Details view listed them.
    pub facts: Vec<super::inspector::Fact>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub tags: Vec<super::inspector::Tag>,
    /// Its services, the desktop and every forwarded port: the same model the inspector drew.
    pub services: super::inspector::ServicesModel,
    pub usage: UsageLine,
    pub animate: bool,
}

/// The harness's usage for this box, read for its computer.
pub fn usage(s: &State, h: &Host, b: &Sandbox) -> UsageLine {
    let none = |pill: &str, title: &str, empty: &str| UsageLine {
        pill: pill.into(),
        short: if pill == "No harness" { pill.into() } else { "No usage".into() },
        hot: false,
        title: title.into(),
        empty: Some(empty.into()),
        rows: Vec::new(),
    };
    let Some(name) = b.harness_name() else { return none("No harness", "Harness usage", "No harness.") };
    let short = name.split_whitespace().next().unwrap_or(&name).to_owned();
    let reading = b
        .config
        .harness_config_id
        .as_ref()
        .and_then(|id| s.usage.computers().get(h.id()).and_then(|c| c.snapshot.readings.get(id)));
    let Some(reading) = reading.filter(|r| !r.windows.is_empty()) else {
        return none(
            &format!("{short} · no usage reported"),
            &format!("{name} usage"),
            &format!("{name} reports no usage Discobox can read."),
        );
    };
    let now = crate::features::usage::unix_now();
    let rows: Vec<UsageRow> = reading
        .windows
        .iter()
        .take(2)
        .map(|w| UsageRow {
            title: crate::ui::usage::short_title(&w.title).to_owned(),
            used: Number(f64::from((w.used / 100.0).clamp(0.0, 1.0) as f32)),
            text: format!("{:.0}% · {}", w.used, crate::ui::usage::reset_labels(w.reset, now).0),
            hot: card::is_close(&w.title, w.used),
        })
        .collect();
    let session = &reading.windows[0];
    let (pill, short) = pill_texts(&short, &reading.windows);
    UsageLine {
        pill,
        short,
        hot: card::is_close(&session.title, session.used),
        title: format!("{name} usage"),
        empty: None,
        rows,
    }
}

/// The pill's long and short text. The first window names itself ("5h" or "wk"), so a
/// weekly-only reading is never called a 5-hour one.
fn pill_texts(name: &str, windows: &[crate::features::usage::Window]) -> (String, String) {
    let first = &windows[0];
    let label = match first.title.as_str() {
        "5-hour window" => "5h",
        "Weekly" => "wk",
        other => other,
    };
    match windows.get(1) {
        Some(week) => (
            format!("{name} {:.0}% · {label} / {:.0}% wk", first.used, week.used),
            format!("{:.0}% / {:.0}%", first.used, week.used),
        ),
        None => (format!("{name} {:.0}% · {label}", first.used), format!("{:.0}%", first.used)),
    }
}

/// The panel's tab, kept to the ones this workspace has: Workers and Activity are a manager's.
pub fn tab(s: &State, manager: bool) -> PanelTab {
    match s.shell.panel().tab() {
        PanelTab::Workers | PanelTab::Activity if !manager => PanelTab::Overview,
        tab => tab,
    }
}

/// The box switcher's label: what the panel is about. A plain box has no one to switch to.
fn switch(tree: &Tree, h: &Host, b: &Sandbox) -> Option<String> {
    if crate::features::managers::is_manager(b) {
        Some("Manager".into())
    } else {
        tree.owner_of_task(&BoxRef::new(h.id(), &b.id)).map(|_| "Task".into())
    }
}

/// The grip above the floating panel's header: drag it to move the panel, or focus it and use the
/// arrow keys (Shift for a bigger step). A drag stays in Rust; the script places it as the
/// `panelGrip` host node.
pub fn grip(p: &crate::theme::Palette) -> rune::El {
    use rune::{Key, el, row};
    let dot = || el().size(4.0, 4.0).radius(2.0).fill(p.text_tertiary);
    row()
        .key("panel-grip")
        .w_full()
        .h(14.0)
        .gap(3.0)
        .center()
        .cursor(rune::Cursor::Grab)
        .role("button")
        .label("Move the panel")
        .help("Drag to move the panel. Arrow keys nudge it.")
        .focusable(true)
        .on_drag(|s: &mut State, drag, _| s.drag_panel(drag.phase, drag.dx, drag.dy, drag.cancelled()))
        .on_key(|s: &mut State, ev, _| {
            let step = if ev.mods.shift { 64.0 } else { 16.0 };
            let (dx, dy) = match ev.key {
                Key::Left => (-step, 0.0),
                Key::Right => (step, 0.0),
                Key::Up => (0.0, -step),
                Key::Down => (0.0, step),
                _ => return false,
            };
            s.nudge_panel(dx, dy);
            true
        })
        .child(dot())
        .child(dot())
        .child(dot())
}

/// The switcher's menu: this box, its manager and the manager's workers, and for a manager the
/// way to its page or back. Choosing a box selects it; the panel stays open.
pub fn box_menu(s: &State, tx: &mut rune::Tx) {
    use rune::{PopupItem, PopupMenu};
    let Some((h, b)) = s.selected_box() else { return };
    let tree = crate::features::managers::derive([h]);
    let group = tree.manager_or_self(&BoxRef::new(h.id(), &b.id));
    // An archived manager has no group, and still has its own line.
    let top = group.map(|m| m.b).or_else(|| Some(b).filter(|b| crate::features::managers::is_manager(b)));
    let Some(top) = top else { return };
    let mut menu = PopupMenu::new();
    let mut ids = vec![top.id.clone()];
    menu = menu.item(
        PopupItem::new(format!("box:{}", top.id), format!("Manager \u{2014} {}", top.title())).checked(top.id == b.id),
    );
    for w in group.map_or(&[][..], |m| &m.workers) {
        ids.push(w.b.id.clone());
        menu = menu.item(
            PopupItem::new(format!("box:{}", w.b.id), format!("Task \u{2014} {}", w.b.title())).checked(w.b.id == b.id),
        );
    }
    if top.id == b.id {
        let page = s.manager_tab().is_page();
        menu = menu.separator().item(PopupItem::new("page", if page { "Its task" } else { "Manager page" }));
    }
    let host = h.id().to_owned();
    tx.popup_menu(menu, "panel-box", move |s: &mut State, picked, _tx| match picked {
        Some("page") => {
            let to = if s.manager_tab().is_page() {
                crate::features::shell::ManagerTab::Terminal
            } else {
                crate::features::shell::ManagerTab::Overview
            };
            s.set_manager_tab(to);
        }
        Some(other) => {
            if let Some(id) = other.strip_prefix("box:").filter(|id| ids.iter().any(|i| i == id)) {
                s.select(BoxRef::new(&host, id));
            }
        }
        None => {}
    });
}

pub fn model(s: &State, h: &Host, b: &Sandbox, animate: bool) -> PanelModel {
    let manager = crate::features::managers::is_manager(b);
    let tree = crate::features::managers::derive([h]);
    let workers = managers::workers(&tree, h, b);
    let details = super::inspector::model(s, h, b);
    let (jobs, jobs_error) = if manager {
        let files = managers::files_view(s, h, b);
        (files.jobs, files.error)
    } else {
        (Vec::new(), None)
    };
    PanelModel {
        docked: s.prefs.panel_docked,
        max_height: s.shell.panel().sections_height(),
        tab: tab(s, manager),
        shortcut: crate::keys::display(crate::keys::PANEL_CHORD),
        name: b.title().to_owned(),
        switch: switch(&tree, h, b),
        manager,
        needs: managers::needs(s, h, b, workers),
        needs_unreadable: s.approvals.error().is_some(),
        needs_unread: s.approvals.unread(),
        workers: managers::worker_rows(s, h, workers),
        jobs,
        jobs_error,
        activity: if manager { managers::activity(s, h, b) } else { Vec::new() },
        facts: {
            let mut facts = details.facts;
            facts.extend(stat_facts(b));
            facts
        },
        description: details.description,
        tags: details.tags,
        services: details.services,
        usage: usage(s, h, b),
        animate,
    }
}

/// The readings the header's stats pill shows, and when the box was last active.
fn stat_facts(b: &Sandbox) -> Vec<super::inspector::Fact> {
    let stats = crate::resources::box_stats(b);
    let fact = |label: &str, value: String| super::inspector::Fact { label: label.into(), value };
    let mut facts = Vec::new();
    facts.extend(stats.cpu.map(|v| fact("CPU", v)));
    facts.extend(stats.memory.map(|v| fact("Memory", v)));
    facts.extend(stats.disk.map(|v| fact("Disk", v)));
    if let Some(at) = b.runtime.last_active_at.as_deref().and_then(crate::activity::parse_server_date) {
        facts.push(fact("Last active", managers::ago((crate::activity::now() - at).max(0.0) as i64)));
    }
    facts
}

/// What a script may ask of the panel (`Action::Panel`): a pill, the toggle, Dock or Undock, or
/// the box switcher.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/panel.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PanelAction {
    Open {
        tab: PanelTab,
    },
    Toggle {},
    Dock {
        docked: bool,
    },
    /// Switches the panel to this box's manager or workers (Rust popup).
    BoxMenu {},
}

pub fn apply(s: &mut State, action: PanelAction, tx: Option<&mut Tx>) {
    match action {
        PanelAction::Open { tab } => s.open_panel(tab),
        PanelAction::Toggle {} => s.toggle_panel(),
        PanelAction::Dock { docked } => s.dock_panel(docked),
        PanelAction::BoxMenu {} => {
            if let Some(tx) = tx {
                box_menu(s, tx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pill_texts;
    use crate::features::usage::Window;

    fn window(title: &str, used: f64) -> Window {
        Window { title: title.into(), used, reset: None }
    }

    #[test]
    fn a_weekly_only_reading_is_not_called_five_hour() {
        let (pill, short) = pill_texts("Claude", &[window("Weekly", 40.0)]);
        assert_eq!(pill, "Claude 40% · wk");
        assert_eq!(short, "40%");
        let (pill, _) = pill_texts("Claude", &[window("5-hour window", 10.0)]);
        assert_eq!(pill, "Claude 10% · 5h");
        let (pill, short) = pill_texts("Claude", &[window("5-hour window", 10.0), window("Weekly", 20.0)]);
        assert_eq!(pill, "Claude 10% · 5h / 20% wk");
        assert_eq!(short, "10% / 20%");
    }
}
