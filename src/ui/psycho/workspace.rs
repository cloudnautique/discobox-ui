//! The selected box's header and its stopped bar, from the `boxes` area plus what the workspace
//! adds (files, desktop, editors). Drawn by `psycho/workspace/header.tsx`.

use super::Action;
use super::boxes::{self, BoxItem, BoxKey};
use crate::app::{BoxRef, Host, State, actions::Action as BoxAction};
use crate::editor::Editor;
use crate::model::{Lifecycle, Sandbox};
use rune::Tx;
use serde::Serialize;

/// The header's primary button: Start, Stop or Restore.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Primary {
    /// `start`, `stop` or `unarchive`.
    pub id: String,
    pub title: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct EditorChoice {
    pub id: String,
    pub name: String,
}

/// The editor picker.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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

/// `StoppedBoxBar` (§1.3), when the box isn't running.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Stopped {
    /// Starting, or a start is in flight.
    pub starting: bool,
    /// What preparing the box reports while it starts.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preparation: Option<String>,
    pub archived: bool,
    /// Start applies to this box.
    pub can_start: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<Stopped>,
    /// Status lights may spin: the window is active and motion isn't reduced.
    pub animate_lights: bool,
}

pub fn primary_action(b: &Sandbox) -> BoxAction {
    if b.is_archived() {
        BoxAction::Restore
    } else if b.has_running_runtime() {
        BoxAction::Stop
    } else {
        BoxAction::Start
    }
}

pub fn model(s: &State, h: &Host, b: &Sandbox, animate_lights: bool) -> WorkspaceHeaderModel {
    let target = BoxRef::new(&h.id, &b.id);
    let pending = s.is_pending(&target);
    let primary = primary_action(b);
    let editors = s.editor.installed.as_slice();
    let preferred = s
        .prefs
        .last_box_editor
        .as_deref()
        .and_then(|saved| editors.iter().find(|e| e.id() == saved))
        .or(if let [editor] = editors { Some(editor) } else { None });
    let life = b.lifecycle();
    WorkspaceHeaderModel {
        item: boxes::item(s, h, b),
        files_visible: s.files.visible,
        desktop_opening: s.desktops.is_opening(),
        desktop_enabled: !s.desktops.is_opening() && !pending && b.is_running() && h.connection.is_connected(),
        primary: primary.available(b).then(|| Primary {
            id: primary.id().to_owned(),
            title: primary.title().to_owned(),
            enabled: s.can_box_action(&target, primary),
        }),
        editor: EditorPicker {
            preferred: preferred.map(|e| EditorChoice { id: e.id().to_owned(), name: e.name().to_owned() }),
            looking: s.editor.looking_for_editors(),
            enabled: s.can_open_editor(),
        },
        stopped: (!b.has_running_runtime()).then(|| Stopped {
            starting: life == Lifecycle::Starting
                || s.pending_actions.iter().any(|(t, a)| *t == target && a == "start"),
            preparation: b.preparation_status.clone().filter(|p| !p.is_empty()),
            archived: b.is_archived(),
            can_start: BoxAction::Start.available(b),
        }),
        animate_lights,
    }
}

/// The selected box, when `key` names it: the header acts only on the box it shows.
fn selected(s: &State, key: &BoxKey) -> bool {
    s.selected.as_ref() == Some(&key.as_ref())
}

/// Runs a workspace header action.
pub fn apply(s: &mut State, action: Action, tx: Option<&mut Tx>) {
    match action {
        Action::StartBox { key } => {
            if selected(s, &key) && s.can_box_action(&key.as_ref(), BoxAction::Start) {
                s.start_selected();
            }
        }
        Action::ToggleFiles {} => s.toggle_files(),
        Action::OpenDesktopWindow {} => s.open_desktop(),
        Action::OpenEditor { editor } => {
            if let (Some(tx), Some(editor)) = (tx, Editor::ALL.into_iter().find(|e| e.id() == editor))
                && s.can_open_editor()
            {
                crate::ui::editor::choose_editor(s, tx, editor);
            }
        }
        Action::EditorMenu {} => {
            if let Some(tx) = tx
                && s.can_open_editor()
            {
                crate::ui::editor::editor_menu(s, tx);
            }
        }
        Action::ToolsMenu {} => {
            if let Some(tx) = tx {
                crate::ui::audit_tools::tools_menu(tx);
            }
        }
        Action::BoxMenu { key } => {
            if let Some(tx) = tx
                && s.host(&key.host).and_then(|h| h.find(&key.id)).is_some()
            {
                crate::ui::sidebar::box_menu(s, &key.as_ref(), "box-more", tx);
            }
        }
        _ => {}
    }
}
