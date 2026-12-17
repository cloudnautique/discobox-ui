//! The selected box's header B, from the `boxes` area plus what the workspace adds (files,
//! desktop, the pill bar). Drawn by `psycho/workspace/header.tsx`.

use super::boxes::{self, BoxItem, BoxKey};
use crate::app::{BoxRef, Host, State};
use crate::editor::Editor;
use crate::features::boxes::Action as BoxAction;
use crate::features::managers::Tree;
use crate::features::new_box::SourceDelivery;
use crate::model::{Lifecycle, Sandbox};
use crate::ui::bound;
use rune::Tx;
use serde::{Deserialize, Serialize};

/// The header's primary button: Start, Stop or Restore.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/workspace.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Primary {
    /// `start`, `stop` or `unarchive`.
    pub id: String,
    pub title: String,
    pub enabled: bool,
    /// Key suffix (`ui::bound::suffix`): the box and the action.
    pub bind: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/workspace.ts"))]
#[serde(rename_all = "camelCase")]
pub struct EditorChoice {
    pub id: String,
    pub name: String,
    /// Key suffix (`ui::bound::suffix`): the box and the editor.
    pub bind: String,
}

/// *Open in editor*: the preferred editor by name, and the menu of every editor.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/workspace.ts"))]
#[serde(rename_all = "camelCase")]
pub struct EditorPicker {
    /// The last editor used, or the only one installed.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preferred: Option<EditorChoice>,
    /// Still discovering installed editors.
    pub looking: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/workspace.ts"))]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceHeaderModel {
    #[serde(rename = "box")]
    pub item: BoxItem,
    /// The Files pane is showing instead of the terminal.
    pub files_visible: bool,
    pub desktop_opening: bool,
    /// The desktop can open: running, reachable, nothing pending.
    pub desktop_enabled: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary: Option<Primary>,
    pub editor: EditorPicker,
    /// Status lights may spin: the window is active and motion isn't reduced.
    pub animate_lights: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/workspace.ts"))]
#[serde(rename_all = "camelCase")]
pub enum BoxStateKind {
    Working,
    Stopped,
    Failed,
}

/// `StoppedBoxBar` (UX-SPEC §1.3) as a row of header B: how a start is going, why the box's
/// repository never reached it, or that it is stopped.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/workspace.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BoxState {
    pub kind: BoxStateKind,
    pub title: String,
    pub detail: String,
}

/// The pill bar of header B (§3). Slice 2 has the Needs and Ports pills; the panel's own
/// pills (workers, usage, and the toggle with its chord) come with the panel.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/workspace.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PillBar {
    /// Pending requests for this box.
    pub needs: u32,
    /// Every forwarded port, the desktop included: the same count Services lists.
    pub ports: u32,
    /// CPU, memory and disk from the listing, in a line; empty when it reported none. The panel's
    /// Details lists the same readings.
    pub stats: String,
    /// The stats pill has room beside everything else at full size.
    pub stats_fit: bool,
    /// Workers under a manager.
    pub workers: u32,
    /// The harness's usage, in a line.
    pub usage: super::panel::UsageLine,
    /// The panel is open or docked: the bar's outline is accent.
    pub open: bool,
    /// The panel's shortcut, as this platform writes it.
    pub shortcut: String,
    /// How much of the pill bar the header has room for: 0 all of it, 1 the usage as numbers,
    /// 2 and no shortcut hint, 3 and no usage pill, 4 and no ports or workers pills, 5 and a
    /// shorter name column. The menu never leaves the window.
    pub compact: u8,
}

/// Header B for a box (§2): one 52-high row. A manager's own header comes with its page.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/workspace.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BoxHeaderModel {
    pub header: WorkspaceHeaderModel,
    /// Two letters for the tile.
    pub initials: String,
    /// What follows the lifecycle: `<repo> · <branch>`, `Manager · <repo>`, or the worker's line.
    pub sub: String,
    /// *Details* (the panel at its Details section) is showing.
    pub details: bool,
    /// The box's family has tasks: the header's *Show tasks*, and whether the rail shows them.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tasks: Option<bool>,
    /// *Maximize Agent* is on: the header offers the way back.
    pub maximized: bool,
    /// How much of the editor and workspace tools buttons the header has room for. The box menu
    /// always has both.
    pub tools: ToolsFit,
    pub pills: PillBar,
    /// The row under the header while the box isn't running.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<BoxState>,
    /// A manager's status and tabs, when this box is a manager.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manager: Option<super::managers::ManagerHeader>,
    /// A worker's tab, when this box is a worker: Activity, Terminal or Files.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worker: Option<crate::features::shell::WorkerTab>,
}

/// The header's editor and workspace tools buttons, as room allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/workspace.ts"))]
#[serde(rename_all = "camelCase")]
pub enum ToolsFit {
    /// Neither: they are in the box menu.
    Menu,
    /// The editor menu's icon.
    Editor,
    /// Both icons.
    Icons,
    /// Both icons, and the preferred editor by name.
    Named,
}

/// `terraform-manager` → `TM`, `Triage 4 new issues` → `T4`: the first letters of its first two
/// words; one word gives its first two.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    let letters: String = match words.as_slice() {
        [] => String::new(),
        [one] => one.chars().take(2).collect(),
        [first, second, ..] => first.chars().take(1).chain(second.chars().take(1)).collect(),
    };
    letters.to_uppercase()
}

/// The line under a box's name in header B, after its lifecycle.
pub fn header_sub(tree: &Tree, h: &Host, b: &Sandbox) -> String {
    let repo = || b.tag("repo").map(str::to_owned).or_else(|| b.repository());
    if crate::features::managers::is_manager(b) {
        return format!("Manager · {}", repo().unwrap_or_else(|| "No repository yet".into()));
    }
    if let Some(m) = tree.owner_of_task(&BoxRef::new(h.id(), &b.id)) {
        let name = b.config.name.clone().filter(|n| !n.is_empty());
        let mut parts: Vec<String> = name.into_iter().collect();
        parts.push(format!("a task for {}", m.b.title()));
        return parts.join(" · ");
    }
    [b.repository(), b.branch()].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

pub fn box_header_model(s: &State, h: &Host, b: &Sandbox, animate_lights: bool, width: f32) -> BoxHeaderModel {
    let ports = if s.services.workspace().is_for(h.id(), &b.id) { s.services.workspace().ports().count() } else { 0 };
    let tree = crate::features::managers::derive([h]);
    let workers = super::managers::workers(&tree, h, b);
    let needs = super::managers::needs(s, h, b, workers).len() as u32;
    let manager = crate::features::managers::is_manager(b).then(|| super::managers::header(s, b, workers, needs > 0));
    let mut model = BoxHeaderModel {
        header: model(s, h, b, animate_lights),
        initials: initials(b.title()),
        sub: {
            // With several computers connected and none picked, the header names this box's too.
            let many = s.prefs.scope.is_none() && s.hosts.iter().filter(|h| h.connection().is_connected()).count() > 1;
            let sub = header_sub(&tree, h, b);
            match (many, sub.is_empty()) {
                (false, _) => sub,
                (true, true) => h.name().to_owned(),
                (true, false) => format!("{sub} \u{b7} {}", h.name()),
            }
        },
        details: s.details_showing(),
        tasks: s.has_tasks().then(|| s.task_rail_visible()),
        maximized: s.in_focus_mode(),
        tools: ToolsFit::Menu,
        pills: PillBar {
            needs,
            ports: ports as u32,
            stats: crate::resources::box_stats(b).pill(),
            stats_fit: false,
            workers: manager.as_ref().map_or(0, |m| m.workers),
            usage: super::panel::usage(s, h, b),
            open: s.panel_showing(),
            shortcut: crate::keys::display(crate::keys::PANEL_CHORD),
            compact: 0,
        },
        state: box_state(s, h, b),
        manager,
        worker: s.worker_tab().filter(|_| s.selection.selected().is_some_and(|t| t.host == h.id() && t.id == b.id)),
    };
    model.tools = tools_fit(&model, width);
    model.pills.compact = compact_level(&model, width);
    model.pills.stats_fit = stats_fit(&model, width);
    model
}

/// The name column beside the tile; the script shortens it at level 5.
const NAME_WIDTH: f32 = 120.0;

/// A pill's width: its text, its padding and the gap after it (11 pt text, estimated).
fn pill_width(text: &str) -> f32 {
    text.chars().count() as f32 * 5.6 + 21.0
}

/// The attention dot a hot pill draws before its text, with its gap.
const HOT_DOT: f32 = 12.0;

/// The *N needs you* pill: always hot, with semibold text. Measured in a scene it draws about 24
/// wider than [`pill_width`]; this keeps two points to spare.
pub(crate) fn needs_pill_width(needs: u32) -> f32 {
    pill_width(&format!("{needs} needs you")) + 26.0
}

/// The usage pill, `full` or as bare numbers. Its text is 12 pt, wider than [`pill_width`]'s 11 pt
/// guess, and its `%`, digits and capitals wider still (measured in a scene: about 24 over the
/// guess for *claude-sonnet 38% · 5h / 62% wk*, 16 for *claude-sonnet · no usage reported*). A
/// hot one adds its dot and semibold text.
pub(crate) fn usage_pill_width(usage: &super::panel::UsageLine, full: bool) -> f32 {
    let text = if full { &usage.pill } else { &usage.short };
    let count = |wide: fn(&char) -> bool| text.chars().filter(wide).count() as f32;
    let wider = 2.0
        + 0.5 * count(|_| true)
        + 4.5 * count(|c| *c == '%')
        + 0.5 * count(char::is_ascii_digit)
        + 6.0 * count(char::is_ascii_uppercase);
    pill_width(text) + wider + if usage.hot { HOT_DOT + 2.0 } else { 0.0 }
}

/// The stats pill is the first piece to go: it shows only when everything else is in full and it
/// still fits. The rest of the bar is sized without it, so it never forces them to compact.
fn stats_fit(m: &BoxHeaderModel, width: f32) -> bool {
    !m.pills.stats.is_empty() && m.pills.compact == 0 && compact_level_with(m, width, pill_width(&m.pills.stats)) == 0
}

/// Two icon buttons, each with the row's gap before it.
const TOOL_ICON: f32 = 26.0 + 10.0;

/// What the editor and tools buttons add to the header's width.
fn tools_width(m: &BoxHeaderModel, fit: ToolsFit) -> f32 {
    match fit {
        ToolsFit::Menu => 0.0,
        ToolsFit::Editor => TOOL_ICON,
        ToolsFit::Icons => 2.0 * TOOL_ICON,
        ToolsFit::Named => {
            let name = m.header.editor.preferred.as_ref().map_or(0, |e| e.name.chars().count());
            2.0 * TOOL_ICON + name as f32 * 8.0 + 26.0 + 2.0
        }
    }
}

/// The widest form of the editor and tools buttons that fits. They are actions, so they come
/// before the usage pill's words: the icons only need the rest of the bar without usage, and the
/// name needs it with usage as numbers.
fn tools_fit(m: &BoxHeaderModel, width: f32) -> ToolsFit {
    let fits = |fit, level| header_width(m, fit, level, 0.0) <= width;
    if m.header.editor.preferred.is_some() && fits(ToolsFit::Named, 1) {
        ToolsFit::Named
    } else if fits(ToolsFit::Icons, 3) {
        ToolsFit::Icons
    } else if fits(ToolsFit::Editor, 4) {
        ToolsFit::Editor
    } else {
        ToolsFit::Menu
    }
}

/// How much of the pill bar fits in `width` beside the rest of header B (§2). The widths are
/// estimates of the script's layout, kept a little generous so the menu stays in the window.
fn compact_level(m: &BoxHeaderModel, width: f32) -> u8 {
    compact_level_with(m, width, 0.0)
}

/// [`compact_level`] with `extra` more points of pill at full size.
fn compact_level_with(m: &BoxHeaderModel, width: f32, extra: f32) -> u8 {
    (0..=4).find(|level| header_width(m, m.tools, *level, extra) <= width).unwrap_or(5)
}

/// What the header was sized as: its pieces as `m` draws them, the stats pill included.
#[cfg(test)]
pub(crate) fn estimated_width(m: &BoxHeaderModel) -> f32 {
    let stats = if m.pills.stats_fit { pill_width(&m.pills.stats) } else { 0.0 };
    header_width(m, m.tools, m.pills.compact, stats)
}

/// The header's width with the pill bar at `level` and the editor and tools buttons as `tools`.
fn header_width(m: &BoxHeaderModel, tools: ToolsFit, level: u8, extra: f32) -> f32 {
    let p = &m.pills;
    let manager = m.manager.is_some();
    let tabs = if manager {
        // Chat, Terminal, Files, Overview, Reports, Scheduled.
        6.0 * 35.0 + 37.0 * 5.8 + 14.0
    } else if m.worker.is_some() {
        3.0 * 35.0 + 21.0 * 5.8 + 16.0
    } else {
        2.0 * 35.0 + 13.0 * 5.8 + 16.0
    };
    // Tile, name column, tabs, menu, the primary action and Desktop/Details, with a gap between
    // each (the spacer's two included) and the padding either side.
    let buttons = if manager { 66.0 + 26.0 } else { 76.0 + 68.0 + 66.0 + 26.0 };
    let children = if manager { 6.0 } else { 8.0 };
    // *Show tasks* and *Restore agent layout*, each with its gap.
    let rail = 36.0 * (u8::from(m.tasks.is_some()) + u8::from(m.maximized)) as f32;
    let fixed = 28.0 + NAME_WIDTH + tabs + rail + buttons + 10.0 * children + 28.0;
    let needs = if p.needs > 0 { needs_pill_width(p.needs) } else { 0.0 };
    let workers = if p.workers > 0 { pill_width(&format!("{} tasks", p.workers)) } else { 0.0 };
    let ports = if p.ports > 0 { pill_width(&format!("{} ports", p.ports)) } else { 0.0 };
    let usage = match level {
        0 => usage_pill_width(&p.usage, true),
        1 | 2 => usage_pill_width(&p.usage, false),
        _ => 0.0,
    };
    // The gap before the toggle is in the pill before it.
    let toggle = 26.0;
    let counts = if level >= 4 { 0.0 } else { workers + ports };
    let bar = 8.0 + needs + counts + usage + toggle + if level == 0 { extra } else { 0.0 };
    fixed + tools_width(m, tools) + bar
}

/// What header B says under its row while the box isn't running. A delivery that failed comes
/// first: the box can't start without its repository, and creating it again would make a second one.
pub fn box_state(s: &State, h: &Host, b: &Sandbox) -> Option<BoxState> {
    if b.has_running_runtime() {
        return None;
    }
    let target = BoxRef::new(h.id(), &b.id);
    let life = b.lifecycle();
    let say = |kind, title: &str, detail: String| Some(BoxState { kind, title: title.to_owned(), detail });
    if let Some(SourceDelivery::Failed(message)) = s.source_deliveries.get(&target).filter(|_| b.is_awaiting_source()) {
        return say(BoxStateKind::Failed, "Source delivery failed", message.clone());
    }
    let pending = s.boxes.pending().iter().find(|(t, _)| *t == target).map(|(_, a)| a.as_str());
    // *Start & Open in…* starts the box too (`State::editor_start_and_open`).
    let starting = matches!(pending, Some("start" | "editor-start"));
    if b.is_awaiting_source() && !starting && !s.is_delivering_source(&target) {
        // Nothing here will end this wait (the app was restarted, or another program made the box),
        // so no spinner promises that it ends.
        let detail = "This task waits for its source, and this window isn\u{2019}t delivering it, so it may never start. Do not create it again.";
        return say(BoxStateKind::Stopped, "Task \u{b7} Needs attention", detail.to_owned());
    }
    if pending.is_some() && !starting {
        return None; // *Working on it…* says it, as it does under the two rows above.
    }
    let preparing = life == Lifecycle::Provisioning && !b.is_repairing();
    if starting || life == Lifecycle::Starting || preparing || b.is_awaiting_source() {
        let detail = s
            .preparation_status(&target, b)
            .unwrap_or_else(|| "Waiting for Discobox to finish preparing this task.".to_owned());
        return say(BoxStateKind::Working, "Starting task…", detail);
    }
    // The rest is about the terminal's saved output, so it shows with the terminal.
    if !s.panes_showing() {
        return None;
    }
    let title = match life {
        Lifecycle::Stopped | Lifecycle::Running => "Task stopped".to_owned(),
        other => format!("Task · {}", other.title()),
    };
    let detail = if b.is_archived() {
        "Restore the task to continue working. Saved terminal output is read-only."
    } else if BoxAction::Start.available(b) {
        "Saved terminal output is read-only. Start the task to continue working."
    } else {
        "Saved terminal output is read-only."
    };
    say(BoxStateKind::Stopped, &title, detail.to_owned())
}

pub fn primary_action(b: &Sandbox) -> BoxAction {
    if b.is_archived() {
        BoxAction::Restore
    } else if b.has_running_runtime() {
        BoxAction::Stop
    } else if b.runtime.state == "failed" {
        // A failed box can't be started; repair is what the box can do.
        BoxAction::Repair
    } else {
        BoxAction::Start
    }
}

pub fn model(s: &State, h: &Host, b: &Sandbox, animate_lights: bool) -> WorkspaceHeaderModel {
    let target = BoxRef::new(h.id(), &b.id);
    let pending = s.is_pending(&target);
    let primary = primary_action(b);
    WorkspaceHeaderModel {
        item: boxes::item(s, h, b),
        files_visible: s.files.visible(),
        desktop_opening: s.desktops.is_opening(),
        desktop_enabled: !s.desktops.is_opening() && !pending && b.is_running() && h.connection().is_connected(),
        primary: primary.available(b).then(|| Primary {
            id: primary.id().to_owned(),
            title: primary.title().to_owned(),
            enabled: s.can_box_action(&target, primary),
            bind: bound::suffix(&[&target.host, &target.id, primary.id()]),
        }),
        editor: EditorPicker {
            preferred: s.editor.preferred(s.prefs.last_box_editor.as_deref()).map(|e| EditorChoice {
                id: e.id().to_owned(),
                name: e.name().to_owned(),
                bind: bound::suffix(&[&target.host, &target.id, e.id()]),
            }),
            looking: s.editor.looking_for_editors(),
            enabled: s.can_open_editor(&target),
        },
        animate_lights,
    }
}

/// The selected box, when `key` names it: the header acts only on the box it shows.
fn selected(s: &State, key: &BoxKey) -> bool {
    s.selection.selected() == Some(&key.as_ref())
}

/// What a script may ask of the workspace header (`Action::Workspace`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/workspace.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum WorkspaceAction {
    /// Shows the Files pane, or the terminal again.
    ToggleFiles {},
    /// *Details*: the panel at its Details section, or tucked again.
    ToggleDetails {},
    /// Opens the selected box's desktop in its own window.
    OpenDesktopWindow {},
    /// Opens the header's box in an editor, by the editor's id.
    OpenEditor { key: BoxKey, editor: String },
    /// The editor picker's menu (Rust popup).
    EditorMenu { key: BoxKey },
    /// The workspace tools menu: Audit and Tools (Rust popup).
    ToolsMenu { key: BoxKey },
    /// The box menu, anchored at the header's `box-more` button (Rust popup).
    BoxMenu { key: BoxKey },
}

/// Runs a workspace header action.
pub fn apply(s: &mut State, action: WorkspaceAction, tx: Option<&mut Tx>) {
    match action {
        WorkspaceAction::ToggleFiles {} => s.toggle_files(),
        WorkspaceAction::ToggleDetails {} => s.toggle_details(),
        WorkspaceAction::OpenDesktopWindow {} => s.open_desktop(),
        WorkspaceAction::OpenEditor { key, editor } => {
            if let (Some(tx), Some(editor)) = (tx, Editor::ALL.into_iter().find(|e| e.id() == editor))
                && selected(s, &key)
            {
                crate::ui::editor::choose(s, tx, key.as_ref(), editor);
            }
        }
        WorkspaceAction::EditorMenu { key } => {
            if let Some(tx) = tx
                && selected(s, &key)
                && s.can_open_editor(&key.as_ref())
            {
                crate::ui::editor::menu(s, key.as_ref(), tx);
            }
        }
        WorkspaceAction::ToolsMenu { key } => {
            if let Some(tx) = tx
                && selected(s, &key)
            {
                crate::ui::audit_tools::menu(key.as_ref(), tx);
            }
        }
        WorkspaceAction::BoxMenu { key } => {
            if let Some(tx) = tx
                && s.host(&key.host).and_then(|h| h.find(&key.id)).is_some()
            {
                crate::ui::sidebar::box_menu(s, &key.as_ref(), "box-more", tx);
            }
        }
    }
}

#[cfg(test)]
mod initials_tests {
    use super::initials;

    #[test]
    fn initials_are_two_uppercase_letters() {
        assert_eq!(initials("terraform-manager"), "TM");
        assert_eq!(initials("Triage 4 new issues"), "T4");
        assert_eq!(initials("billing"), "BI");
        assert_eq!(initials(""), "");
    }
}
