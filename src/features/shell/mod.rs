//! The new shell's navigation: which page the window shows, the tab a manager or worker is on,
//! and the floating panel. Its state is private; the rest of the app reads it through accessors
//! and changes it through the methods here, which take a `View` (to read) or a `Cx` (to write).
//!
//! Everything is behind `shellLayout`: with the classic layout nothing here changes what the
//! window shows.

mod pages;
mod panel;
mod tabs;

use crate::app::BoxRef;
use crate::cx::Cx;
use crate::prefs::{Prefs, ShellLayout};

pub use pages::{HarnessTab, ManagerTab, Page, WorkerTab};
#[cfg(test)]
pub use panel::PANEL_SNAP;
pub use panel::{PANEL_MARGIN, PanelTab};

#[derive(Default)]
pub struct Shell {
    page: Page,
    /// Files fills the workspace (*Maximize*) instead of splitting it with the terminal. Reset
    /// whenever Files opens.
    files_max: bool,
    /// `--classic`: the classic window for this run, whatever `shellLayout` says.
    forced_classic: bool,
    /// `--new-shell`: the managers shell for this run.
    forced_new: bool,
    /// The page a manager is on, for the manager it names; a manager opens on Terminal.
    manager_tab: Option<(BoxRef, ManagerTab)>,
    /// The tab a worker is on, for the worker it names; a worker opens on Activity.
    worker_tab: Option<(BoxRef, WorkerTab)>,
    /// *Show N earlier steps* was pressed for this worker.
    steps_open: Option<BoxRef>,
    panel: panel::Panel,
}

impl Shell {
    pub fn page(&self) -> Page {
        self.page
    }

    pub fn set_page(&mut self, page: Page) {
        self.page = page;
    }

    /// Files fills the workspace.
    pub fn files_max(&self) -> bool {
        self.files_max
    }

    /// Files opens as a split with the terminal; *Maximize* is a second step.
    pub fn files_toggled(&mut self) {
        self.files_max = false;
    }

    /// `--classic` and `--new-shell`: the layout for this run, whatever `shellLayout` says.
    pub fn force_layout(&mut self, classic: bool, new: bool) {
        self.forced_classic = classic;
        self.forced_new = new && !classic;
    }

    /// The managers shell is showing.
    pub fn managers_shell(&self, prefs: &Prefs) -> bool {
        !self.forced_classic && (self.forced_new || prefs.shell_layout == ShellLayout::Managers)
    }

    /// View › New shell and Classic view.
    pub fn set_layout(&mut self, cx: &mut Cx, layout: ShellLayout) {
        self.forced_classic = false;
        self.forced_new = false;
        // Any pick from the menu is the person's choice: classic stays classic from now on.
        if cx.prefs().shell_layout != layout || !cx.prefs().shell_layout_chosen {
            cx.patch_prefs(|p| {
                p.shell_layout = layout;
                p.shell_layout_chosen = true;
            });
        }
    }

    /// A sidebar section (`managers`, `boxes`) or one manager's workers (`workers:<host>/<box>`) is
    /// collapsed. Remembered in prefs.
    pub fn sidebar_collapsed(prefs: &Prefs, key: &str) -> bool {
        prefs.sidebar_collapsed.iter().any(|k| k == key)
    }

    pub fn toggle_sidebar_section(cx: &mut Cx, key: &str) {
        cx.patch_prefs(|p| match p.sidebar_collapsed.iter().position(|k| k == key) {
            Some(at) => drop(p.sidebar_collapsed.remove(at)),
            None => p.sidebar_collapsed.push(key.to_owned()),
        });
    }

    /// *Show N earlier steps* was pressed for this worker.
    pub fn steps_open(&self) -> Option<&BoxRef> {
        self.steps_open.as_ref()
    }

    pub fn show_earlier_steps(&mut self, worker: Option<BoxRef>) {
        self.steps_open = worker;
    }

    /// A different box was selected: its tabs start where a box opens.
    pub fn forget_tabs(&mut self) {
        self.manager_tab = None;
        self.worker_tab = None;
        self.steps_open = None;
    }

    #[cfg(test)]
    pub fn set_files_max(&mut self, on: bool) {
        self.files_max = on;
    }

    #[cfg(test)]
    pub fn set_steps_open(&mut self, worker: Option<BoxRef>) {
        self.steps_open = worker;
    }
}
