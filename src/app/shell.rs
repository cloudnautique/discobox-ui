//! The new shell (docs/design/new-shell): which window the app shows, what its sidebar needs
//! that the inventory doesn't hold (where harnesses stand), and where "+" and Review lead.
//!
//! Everything here is behind `shellLayout`: with the classic layout nothing in this module reads
//! the server or changes what the window shows.

use super::State;
use crate::features::approvals::Key as ApprovalKey;
use crate::prefs::ShellLayout;
use serde::Deserialize;
use std::collections::BTreeMap;

/// What the sidebar's workspace area shows when no box is open.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Page {
    /// The selected box's workspace.
    Box,
    /// Home (§5): shown instead of any box until a box is opened, and what the window opens on.
    #[default]
    Home,
    /// Harnesses (§6) and its Usage tab (§7), from the sidebar's Setup.
    Harnesses(HarnessTab),
    /// Onboarding (§10, §11): the harness step, then the conversation in its box.
    Onboarding(crate::features::onboarding::Step),
    /// Signing a harness in: the sign-in box's terminal under its header (`signin.rs`).
    SignIn,
}

/// The tabs of the Harnesses page.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum HarnessTab {
    #[default]
    Harnesses,
    Usage,
}

/// A manager's tabs (§2), in the header's order. Terminal and Files are its box's panes; the rest
/// are pages.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum ManagerTab {
    #[default]
    Terminal,
    Files,
    Overview,
    Reports,
    Jobs,
}

impl ManagerTab {
    /// A page the app draws, rather than one of the box's own panes.
    pub fn is_page(self) -> bool {
        matches!(self, Self::Overview | Self::Reports | Self::Jobs)
    }
}

/// A worker's tabs, in the header's order (Act 4): Activity is a page, Terminal and Files are its
/// box's panes. A worker opens on Activity.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum WorkerTab {
    #[default]
    Activity,
    Terminal,
    Files,
}

/// The panel's sections (§3). Workers and Activity are a manager's.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum PanelTab {
    #[default]
    Overview,
    /// The box's facts and tags (what the separate Details view used to show).
    Details,
    Services,
    Workers,
    Activity,
}

/// The panel's session state: tucked by default and not persisted. Docked and its corner are
/// preferences (`panelDocked`, `panelCorner`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Panel {
    /// Floating and open over the terminal. A docked panel always shows.
    pub open: bool,
    /// The section it last opened at.
    pub tab: PanelTab,
    /// The room a floating panel has (the terminal's area), and its own size, as last laid out.
    pub area: [f32; 2],
    pub size: [f32; 2],
    /// Where a drag began: the panel's left and top, in points inside the area.
    pub grab: Option<[f32; 2]>,
}

/// The gap a floating panel keeps from the window's edges, and how near an edge a drop snaps.
pub const PANEL_MARGIN: f32 = 8.0;
pub const PANEL_SNAP: f32 = 12.0;

#[derive(Default)]
pub struct Shell {
    pub page: Page,
    /// Files fills the workspace (*Maximize*) instead of splitting it with the terminal. Reset
    /// whenever Files opens.
    pub files_max: bool,
    /// The sidebar's Archived section is open.
    pub archived_open: bool,
    /// Archived boxes ticked for Purge.
    pub archive_picks: Vec<super::BoxRef>,
    /// `--classic`: the classic window for this run, whatever `shellLayout` says.
    pub forced_classic: bool,
    /// `--new-shell`: the managers shell for this run.
    pub forced_new: bool,
    /// The page a manager is on, for the manager it names; a manager opens on Terminal.
    pub manager_tab: Option<(super::BoxRef, ManagerTab)>,
    /// The tab a worker is on, for the worker it names; a worker opens on Activity.
    pub worker_tab: Option<(super::BoxRef, WorkerTab)>,
    /// *Show N earlier steps* was pressed for this worker.
    pub steps_open: Option<super::BoxRef>,
    pub panel: Panel,
    /// A manager's reports and wakes, by computer and box.
    pub manager_files: BTreeMap<(String, String), super::manager_files::ManagerFiles>,
    /// Home's feed and when it was last viewed.
    pub home: super::home::HomeState,
}

impl State {
    /// The managers shell is showing.
    pub fn managers_shell(&self) -> bool {
        !self.shell.forced_classic && (self.shell.forced_new || self.prefs.shell_layout == ShellLayout::Managers)
    }

    /// View › New shell and Classic view.
    pub fn set_shell_layout(&mut self, layout: ShellLayout) {
        self.shell.forced_classic = false;
        self.shell.forced_new = false;
        if self.prefs.shell_layout != layout {
            self.prefs.shell_layout = layout;
            self.prefs_changed();
        }
    }

    /// A sidebar section (`managers`, `boxes`) or one manager's workers (`workers:<host>/<box>`) is
    /// collapsed. Remembered in prefs.
    pub fn sidebar_collapsed(&self, key: &str) -> bool {
        self.prefs.sidebar_collapsed.iter().any(|k| k == key)
    }

    pub fn toggle_sidebar_section(&mut self, key: &str) {
        let list = &mut self.prefs.sidebar_collapsed;
        match list.iter().position(|k| k == key) {
            Some(at) => drop(list.remove(at)),
            None => list.push(key.to_owned()),
        }
        self.prefs_changed();
    }

    /// "+" beside Managers, and Home's buttons for a manager. Never a form (decision 1): the first
    /// step of onboarding is the harness, which is also where a missing one is set up.
    pub fn new_manager(&mut self) {
        // A Getting started box that exists is continued, not started over from step 1.
        if self.onboarding_box().is_some() {
            self.start_onboarding();
            return;
        }
        // From the default harness, whatever was picked the last time.
        self.onboarding.forget_choice();
        self.open_onboarding(crate::features::onboarding::Step::Harness);
    }

    /// *Review* on a Needs you row: the approval sheet, on that request.
    pub fn review_approval_row(&mut self, key: ApprovalKey) {
        // The agent's ready proposal is a *Needs you* item of its own, answered in its sheet.
        if key.kind == "proposal" {
            self.review_proposal();
            return;
        }
        if self.approvals.rows().any(|row| row.key == key) {
            self.open_approvals();
            self.review_approval(key);
        }
    }

    /// The selected box, when it is a manager.
    pub fn selected_manager(&self) -> Option<(&super::Host, &crate::model::Sandbox)> {
        self.selected_box().filter(|(_, b)| super::managers::is_manager(b))
    }

    /// The tab the selected manager shows. Files is the box's own Files pane.
    pub fn manager_tab(&self) -> ManagerTab {
        match &self.shell.manager_tab {
            Some((target, tab)) if self.selected.as_ref() == Some(target) => *tab,
            _ if self.files.visible => ManagerTab::Files,
            _ => ManagerTab::Terminal,
        }
    }

    /// Shows one of the selected manager's tabs.
    pub fn set_manager_tab(&mut self, tab: ManagerTab) {
        let Some(target) = self.selected.clone().filter(|_| self.selected_manager().is_some()) else { return };
        if tab.is_page() {
            self.shell.manager_tab = Some((target, tab));
            return;
        }
        self.shell.manager_tab = None;
        if (tab == ManagerTab::Files) != self.files.visible {
            self.toggle_files();
        }
    }

    /// The selected box is a worker: it has a manager and is not one itself.
    pub fn selected_worker(&self) -> bool {
        self.managers_shell()
            && self
                .selected_box()
                .is_some_and(|(h, b)| super::managers::hue_of(self, &h.id, b).is_some_and(|(_, worker)| worker))
    }

    /// The tab the selected worker shows; `None` for any other box. Activity is the page; a pane
    /// follows the Files pane being open.
    pub fn worker_tab(&self) -> Option<WorkerTab> {
        if !self.selected_worker() {
            return None;
        }
        let explicit =
            self.shell.worker_tab.as_ref().filter(|(t, _)| self.selected.as_ref() == Some(t)).map(|(_, t)| *t);
        Some(match explicit {
            Some(WorkerTab::Activity) | None => WorkerTab::Activity,
            _ if self.files.visible => WorkerTab::Files,
            _ => WorkerTab::Terminal,
        })
    }

    /// The selected worker is on its Activity page.
    pub fn worker_page(&self) -> bool {
        self.worker_tab() == Some(WorkerTab::Activity)
    }

    /// Shows one of the selected worker's tabs.
    pub fn set_worker_tab(&mut self, tab: WorkerTab) {
        let Some(target) = self.selected.clone().filter(|_| self.selected_worker()) else { return };
        self.shell.worker_tab = Some((target, tab));
        if tab != WorkerTab::Activity && (tab == WorkerTab::Files) != self.files.visible {
            self.toggle_files();
        }
        if tab == WorkerTab::Terminal {
            self.request_agent_focus();
        }
    }

    /// The leader's `f`: the selected box's Files tab, whichever tab it was on.
    pub fn show_files_tab(&mut self) {
        if self.selected_worker() {
            self.set_worker_tab(WorkerTab::Files);
        } else if self.selected_manager().is_some() {
            self.set_manager_tab(ManagerTab::Files);
        } else if !self.files.visible && self.selected_box().is_some() {
            self.toggle_files();
        }
    }

    /// A workspace the panel can sit on: any open box in the new shell.
    pub fn panel_available(&self) -> bool {
        self.managers_shell() && self.selected_box().is_some()
    }

    /// The panel is on screen, floating over the terminal or docked beside it.
    pub fn panel_showing(&self) -> bool {
        self.panel_available() && (self.shell.panel.open || self.prefs.panel_docked)
    }

    /// Where a pill, the chord or a panel control leaves the keyboard: with the agent, when the
    /// workspace is on its terminal, so typing goes there (and tucks a floating panel).
    fn panel_focus_terminal(&mut self) {
        if !self.files.visible && !self.manager_tab().is_page() && !self.worker_page() {
            self.request_agent_focus();
        }
    }

    /// Files hides the terminal: the classic window's Files pane always does, and the new shell's
    /// does only when maximized. Otherwise the workspace is split and the terminal stays live.
    pub fn files_cover_terminal(&self) -> bool {
        self.files.visible && (!self.managers_shell() || self.shell.files_max)
    }

    /// *Maximize* / *Restore* on the Files split.
    pub fn toggle_files_max(&mut self) {
        if self.files.visible && self.managers_shell() {
            self.shell.files_max = !self.shell.files_max;
            if !self.shell.files_max {
                self.request_agent_focus();
            }
        }
    }

    /// *Close*, or Esc outside the terminal: back to the terminal alone, with the keyboard in it.
    pub fn close_files(&mut self) {
        if self.files.visible {
            self.toggle_files();
            self.shell.files_max = false;
            self.request_agent_focus();
        }
    }

    /// The panel is showing its Details section: the header's *Details* button is lit.
    pub fn details_showing(&self) -> bool {
        self.panel_showing() && self.shell.panel.tab == PanelTab::Details
    }

    /// The header's *Details*: the panel at its Details section, or tucked again.
    pub fn toggle_details(&mut self) {
        if !self.panel_available() {
            return;
        }
        if self.details_showing() {
            if self.prefs.panel_docked {
                self.shell.panel.tab = PanelTab::Overview;
            } else {
                self.shell.panel.open = false;
            }
        } else {
            self.open_panel(PanelTab::Details);
        }
    }

    /// Opens the panel at a section, from a pill. Docked, it stays docked and switches section.
    pub fn open_panel(&mut self, tab: PanelTab) {
        if !self.panel_available() {
            return;
        }
        self.shell.panel = Panel { open: true, tab, ..self.shell.panel };
        self.panel_focus_terminal();
    }

    /// The toggle pill and the chord: opens the panel at its last section, or tucks it. Docked,
    /// it tucks and floats again.
    pub fn toggle_panel(&mut self) {
        if !self.panel_available() {
            return;
        }
        if self.prefs.panel_docked {
            self.prefs.panel_docked = false;
            self.shell.panel.open = false;
            self.prefs_changed();
        } else {
            self.shell.panel.open = !self.shell.panel.open;
        }
        self.panel_focus_terminal();
    }

    /// A key typed in the terminal: a floating panel tucks back into the pill bar. A docked one
    /// stays.
    pub fn tuck_panel(&mut self) -> bool {
        let open = self.managers_shell() && self.shell.panel.open;
        self.shell.panel.open = false;
        open
    }

    /// Docks the panel beside the terminal, or floats it over it again (§3).
    pub fn dock_panel(&mut self, docked: bool) {
        if !self.panel_available() || self.prefs.panel_docked == docked {
            return;
        }
        self.prefs.panel_docked = docked;
        self.shell.panel.open = !docked;
        self.prefs_changed();
        self.panel_focus_terminal();
    }

    /// What the panel may move across: the area less its own size and a margin on each side.
    fn panel_room(&self) -> Option<[f32; 2]> {
        let (a, z) = (self.shell.panel.area, self.shell.panel.size);
        (a[0] > 0.0 && z[0] > 0.0)
            .then(|| [(a[0] - z[0] - 2.0 * PANEL_MARGIN).max(0.0), (a[1] - z[1] - 2.0 * PANEL_MARGIN).max(0.0)])
    }

    /// The floating panel's left and top inside its area: where it was dropped, or its corner.
    /// None until it and its area have been laid out once.
    pub fn panel_offset(&self) -> Option<[f32; 2]> {
        let room = self.panel_room()?;
        let at = self.prefs.panel_position.unwrap_or_else(|| {
            let i = crate::prefs::PanelCorner::ALL.iter().position(|c| *c == self.prefs.panel_corner).unwrap_or(1);
            crate::prefs::PanelPosition { x: if i % 2 == 0 { 0.0 } else { 1.0 }, y: if i < 2 { 0.0 } else { 1.0 } }
        });
        Some([
            PANEL_MARGIN + at.x.clamp(0.0, 1.0) as f32 * room[0],
            PANEL_MARGIN + at.y.clamp(0.0, 1.0) as f32 * room[1],
        ])
    }

    /// Puts the panel's left and top at a point in its area, kept inside it; `snap` pulls it to
    /// an edge it is within `PANEL_SNAP` of.
    fn place_panel(&mut self, left: f32, top: f32, snap: bool) {
        let Some(room) = self.panel_room() else { return };
        let frac = |v: f32, room: f32| {
            let v = v - PANEL_MARGIN;
            if room <= 0.0 || v <= 0.0 || (snap && v < PANEL_SNAP) {
                0.0
            } else if v >= room || (snap && room - v < PANEL_SNAP) {
                1.0
            } else {
                f64::from(v / room)
            }
        };
        let at = crate::prefs::PanelPosition { x: frac(left, room[0]), y: frac(top, room[1]) };
        if self.prefs.panel_position != Some(at) {
            self.prefs.panel_position = Some(at);
        }
    }

    /// A drag of the panel's grip: it follows the pointer, and a drop snaps and is remembered.
    pub fn drag_panel(&mut self, phase: rune::Phase, dx: f32, dy: f32, cancelled: bool) {
        match phase {
            rune::Phase::Down => self.shell.panel.grab = self.panel_offset(),
            rune::Phase::Move => {
                if let Some([x, y]) = self.shell.panel.grab {
                    self.place_panel(x + dx, y + dy, false);
                }
            }
            rune::Phase::Up => {
                if let Some([x, y]) = self.shell.panel.grab.take() {
                    if cancelled {
                        self.place_panel(x, y, false);
                    } else {
                        self.place_panel(x + dx, y + dy, true);
                    }
                    self.prefs_changed();
                }
            }
        }
    }

    /// The grip's arrow keys: the panel moves a step and is remembered.
    pub fn nudge_panel(&mut self, dx: f32, dy: f32) {
        if let Some([x, y]) = self.panel_offset() {
            self.place_panel(x + dx, y + dy, false);
            self.prefs_changed();
        }
    }

    /// Home, shown instead of a box's workspace.
    /// Setup's Harnesses icon, and the panel's Usage link: the page in place of any box.
    pub fn open_harnesses(&mut self, tab: HarnessTab) {
        self.shell.page = Page::Harnesses(tab);
        self.selected = None;
        self.live_selection = None;
        self.box_selection.clear();
    }

    pub fn open_home(&mut self) {
        self.shell.page = Page::Home;
        self.selected = None;
        self.live_selection = None;
        self.box_selection.clear();
    }

    /// Reads each computer's harness configurations while the new shell shows.
    pub(super) fn tick_shell(&mut self, now: f64) -> bool {
        if !self.managers_shell() {
            return false;
        }
        // A box opened from anywhere leaves Home.
        self.sync_onboarding();
        // The Getting started row opens its step, with the box selected and shown together.
        if let Some(sel) = self.onboarding_row_selected() {
            self.open_onboarding_agent(&sel);
        }
        self.tick_onboarding();
        self.tick_harness();
        if self.selected.is_some() && !self.on_onboarding_agent() && !self.on_signin() {
            self.shell.page = Page::Box;
        }
        let mut changed = false;
        changed |= self.tick_manager_files(now);
        changed |= self.tick_home(crate::activity::now());
        changed |= self.tick_harness_configs();
        changed
    }

    pub(super) fn shell_wake(&self) -> Option<f64> {
        if !self.managers_shell() || self.prefs.discobox_refresh_policy.manual {
            return None;
        }
        self.harness
            .configs_wake()
            .into_iter()
            .chain(self.manager_files_wake())
            .chain(self.harness.signin_wake())
            .reduce(f64::min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Msg;
    use crate::features::harness::Health;
    use crate::hosts;
    use crate::prefs::Prefs;

    fn shell_state() -> State {
        let mut s = State::new(vec![hosts::demo()], Prefs::default());
        s.prefs.shell_layout = ShellLayout::Managers;
        s.jobs.set_inline(true);
        s.connect_all();
        for t in 0..4 {
            s.tick(f64::from(t));
        }
        s
    }

    #[test]
    fn the_shell_switch_follows_the_pref_and_the_run_flags() {
        let mut s = State::new(vec![hosts::demo()], Prefs::default());
        assert!(!s.managers_shell(), "classic until told otherwise");
        s.set_shell_layout(ShellLayout::Managers);
        assert!(s.managers_shell());
        s.shell.forced_classic = true;
        assert!(!s.managers_shell(), "--classic wins for the run");
        s.set_shell_layout(ShellLayout::Classic);
        assert!(!s.managers_shell() && !s.shell.forced_classic);
        s.shell.forced_new = true;
        assert!(s.managers_shell(), "--new-shell shows it for the run");
    }

    #[test]
    fn harnesses_are_read_only_while_the_new_shell_shows() {
        let mut s = State::new(vec![hosts::demo()], Prefs::default());
        s.jobs.set_inline(true);
        s.connect_all();
        for t in 0..4 {
            s.tick(f64::from(t));
        }
        assert_eq!(s.harness_health(), Health::Loading, "classic never reads them");
        s.set_shell_layout(ShellLayout::Managers);
        for t in 4..8 {
            s.tick(f64::from(t));
        }
        assert_eq!(s.harness_health(), Health::Ready, "the demo has configured harnesses");
    }

    #[test]
    fn a_refused_sign_in_asks_for_harnesses_and_requests_every_five_minutes_not_every_few_seconds() {
        let mut s = State::new(vec![hosts::demo_refused()], Prefs::default());
        s.set_shell_layout(ShellLayout::Managers);
        s.jobs.set_inline(true);
        s.connect_all();
        for t in 0..8 {
            s.tick(f64::from(t));
        }
        assert_eq!(s.harness_health(), Health::Unreadable);
        s.shell_wake().expect("it asks again, eventually");
        let harnesses = s.harness.configs_wake().unwrap_or(f64::INFINITY);
        assert!(harnesses >= 300.0, "harness configs wait minutes after a refusal: {harnesses}");
        // Home's read of the manager's folders, refused too, waits its own two minutes.
        let folders = s.manager_files_wake().expect("Home reads the manager");
        assert!(folders >= 120.0, "a manager's folders wait minutes after a refusal: {folders}");
        let requests = s.approvals_wake().expect("so do requests");
        assert!(requests >= 300.0, "requests wait minutes after a refusal: {requests}");
    }

    #[test]
    fn a_refused_box_details_read_is_not_repeated_every_thirty_seconds() {
        let mut s = State::new(vec![hosts::demo_refused()], Prefs::default());
        s.set_shell_layout(ShellLayout::Managers);
        s.jobs.set_inline(true);
        s.connect_all();
        for t in 0..8 {
            s.tick(f64::from(t));
        }
        s.select(crate::app::BoxRef::new("demo", "demo-ui"));
        for t in 8..16 {
            s.tick(f64::from(t));
        }
        let d = s.details.as_ref().expect("details of the open box");
        assert!(d.error.is_some(), "the refusal is shown");
        assert!(d.next_execs >= 300.0, "its terminals are asked again in minutes: {}", d.next_execs);
    }

    #[test]
    fn plus_opens_the_harness_step_of_onboarding_whether_or_not_one_is_ready() {
        let mut s = shell_state();
        s.new_manager();
        assert_eq!(s.shell.page, Page::Onboarding(crate::features::onboarding::Step::Harness));
        assert!(s.new_box.is_none(), "never a form");
        assert!(s.selected.is_none(), "the step replaces the box");
        s.open_home();
        s.harness.set_configs("demo", Vec::new());
        s.new_manager();
        assert_eq!(s.shell.page, Page::Onboarding(crate::features::onboarding::Step::Harness));
    }

    #[test]
    fn home_clears_the_selection_and_opening_a_box_leaves_it() {
        let mut s = shell_state();
        assert_eq!(s.shell.page, Page::Home, "the window opens on Home");
        assert!(s.selected.is_none(), "and a refresh doesn't pick a box for it");
        s.select(crate::app::BoxRef::new("demo", "demo-ui"));
        s.tick(5.0);
        assert_eq!(s.shell.page, Page::Box);
        s.open_home();
        assert!(s.selected.is_none());
        assert_eq!(s.shell.page, Page::Home);
        let (rows, generation) = (s.hosts[0].boxes.clone(), s.hosts[0].generation);
        s.apply(Msg::Host(crate::jobs::Scope::new("demo", generation), crate::app::HostMsg::Boxes(Ok(rows))), 50.0);
        assert!(s.selected.is_none(), "a refresh doesn't undo Home");
        s.select(crate::app::BoxRef::new("demo", "demo-ui"));
        s.tick(10.0);
        assert_eq!(s.shell.page, Page::Box);
    }

    #[test]
    fn review_opens_the_approval_sheet_on_that_request_and_ignores_an_unknown_one() {
        let mut s = shell_state();
        let key = s.approvals.rows().next().expect("the demo has requests").key.clone();
        s.review_approval_row(ApprovalKey { host: "demo".into(), kind: "credential".into(), id: "nope".into() });
        assert!(!s.approvals.open(), "a request that is gone opens nothing");
        s.review_approval_row(key.clone());
        assert!(s.approvals.open());
        assert_eq!(s.approvals.review().as_ref().map(|r| r.item().key.clone()), Some(key));
    }
}
