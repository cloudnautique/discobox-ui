//! The pane beside a manager's chat (Act 6, §2): Summary, the manager's own terminal, files,
//! services and details, or one of its tasks. The task is the task rail's open task
//! (`features/task_rail`); this holds the rest.

use super::Shell;
use crate::app::BoxRef;
use crate::cx::{Cx, Effect, View};

/// The manager's tabs in the pane, in order.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub enum ManagerPaneTab {
    #[default]
    Terminal,
    Files,
    Services,
    Details,
}

/// What the pane shows.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum PaneShows {
    /// Asks, then *Tasks*, *Scheduled*, *Latest report*, *Repository*.
    Summary,
    Manager(ManagerPaneTab),
    /// The task rail's open task.
    Task,
}

#[derive(Default)]
pub(super) struct Pane {
    /// The manager it shows, on which tab; none while it shows Summary or a task.
    manager: Option<(BoxRef, ManagerPaneTab)>,
    /// The panel icon hid it. Window-wide, like the panel it replaces on a manager.
    hidden: bool,
    /// *N more* was pressed in this manager's Scheduled.
    scheduled_open: Option<BoxRef>,
}

impl Shell {
    /// The manager's own tab in the pane, while the pane shows the manager.
    pub fn pane_manager_tab(&self, v: &View) -> Option<ManagerPaneTab> {
        let (target, tab) = self.pane.manager.as_ref()?;
        (Self::selected_manager(v).is_some() && v.selected == Some(target)).then_some(*tab)
    }

    /// Shows the selected manager in the pane, on `tab`. Its files are the window's Files, which
    /// open with the tab and close when it is left.
    pub fn show_manager_in_pane(&mut self, cx: &mut Cx, tab: ManagerPaneTab) {
        let (target, files_visible) = {
            let v = cx.view();
            (v.selected.cloned().filter(|_| Self::selected_manager(&v).is_some()), v.files_visible)
        };
        let Some(target) = target else { return };
        self.pane.manager = Some((target, tab));
        self.pane.hidden = false;
        self.files_max = false;
        if (tab == ManagerPaneTab::Files) != files_visible {
            cx.emit(Effect::ToggleFiles);
        }
    }

    /// Back to Summary: ✕, Esc, or *Terminal* pressed again. Files closes with the manager.
    pub fn pane_to_summary(&mut self, cx: &mut Cx) {
        let files_visible = cx.view().files_visible;
        if self.pane.manager.take().is_some_and(|(_, tab)| tab == ManagerPaneTab::Files) && files_visible {
            cx.emit(Effect::ToggleFiles);
        }
    }

    /// The panel icon hid the pane.
    pub fn pane_hidden(&self) -> bool {
        self.pane.hidden
    }

    pub fn toggle_pane_hidden(&mut self) {
        self.pane.hidden = !self.pane.hidden;
    }

    /// Something opened in the pane: it shows again.
    pub fn show_pane(&mut self) {
        self.pane.hidden = false;
    }

    /// *N more* was pressed in this manager's Scheduled.
    pub fn scheduled_open(&self) -> Option<&BoxRef> {
        self.pane.scheduled_open.as_ref()
    }

    pub fn open_scheduled(&mut self, manager: Option<BoxRef>) {
        self.pane.scheduled_open = manager;
    }

    /// Another box was selected: its pane opens on Summary.
    pub(super) fn forget_pane(&mut self) {
        self.pane.manager = None;
        self.pane.scheduled_open = None;
    }
}
