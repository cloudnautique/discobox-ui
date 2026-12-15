//! The State side of the shell: what composes onboarding, approvals, home, harness and the
//! managers' files, and thin calls into `features::shell` with a `Cx` or a `View`.

use super::State;
use crate::features::approvals::Key as ApprovalKey;
use crate::features::shell::{HarnessTab, ManagerTab, Page, PanelTab, WorkerTab};
use crate::prefs::ShellLayout;
use crate::{cx, view};

impl State {
    /// Runs a call into the shell with a `Cx` that doesn't lend it, then settles what it asked for.
    fn shelling<R>(&mut self, f: impl FnOnce(&mut crate::features::shell::Shell, &mut crate::cx::Cx) -> R) -> R {
        let mut cx = cx!(self, without_shell);
        let r = f(&mut self.shell, &mut cx);
        self.settle();
        r
    }

    /// The managers shell is showing.
    pub fn managers_shell(&self) -> bool {
        self.shell.managers_shell(&self.prefs)
    }

    /// View › New shell and Classic view.
    pub fn set_shell_layout(&mut self, layout: ShellLayout) {
        self.shelling(|sh, cx| sh.set_layout(cx, layout));
    }

    pub fn sidebar_collapsed(&self, key: &str) -> bool {
        crate::features::shell::Shell::sidebar_collapsed(&self.prefs, key)
    }

    pub fn toggle_sidebar_section(&mut self, key: &str) {
        self.shelling(|_, cx| crate::features::shell::Shell::toggle_sidebar_section(cx, key));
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
        crate::features::shell::Shell::selected_manager(&self.view())
    }

    pub fn manager_tab(&self) -> ManagerTab {
        self.shell.manager_tab(&self.view())
    }

    pub fn set_manager_tab(&mut self, tab: ManagerTab) {
        self.shelling(|sh, cx| sh.set_manager_tab(cx, tab));
    }

    pub fn worker_tab(&self) -> Option<WorkerTab> {
        self.shell.worker_tab(&self.view())
    }

    pub fn worker_page(&self) -> bool {
        self.shell.worker_page(&self.view())
    }

    pub fn set_worker_tab(&mut self, tab: WorkerTab) {
        self.shelling(|sh, cx| sh.set_worker_tab(cx, tab));
    }

    pub fn show_files_tab(&mut self) {
        self.shelling(|sh, cx| sh.show_files_tab(cx));
    }

    pub fn panel_available(&self) -> bool {
        self.shell.panel_available(&self.view())
    }

    pub fn panel_showing(&self) -> bool {
        self.shell.panel_showing(&self.view())
    }

    pub fn files_cover_terminal(&self) -> bool {
        self.shell.files_cover_terminal(&self.view())
    }

    pub fn toggle_files_max(&mut self) {
        self.shelling(|sh, cx| sh.toggle_files_max(cx));
    }

    pub fn close_files(&mut self) {
        self.shelling(|sh, cx| sh.close_files(cx));
    }

    pub fn details_showing(&self) -> bool {
        self.shell.details_showing(&self.view())
    }

    pub fn toggle_details(&mut self) {
        self.shelling(|sh, cx| sh.toggle_details(cx));
    }

    pub fn open_panel(&mut self, tab: PanelTab) {
        self.shelling(|sh, cx| sh.open_panel(cx, tab));
    }

    pub fn toggle_panel(&mut self) {
        self.shelling(|sh, cx| sh.toggle_panel(cx));
    }

    pub fn tuck_panel(&mut self) -> bool {
        let v = view!(self, without_shell);
        self.shell.tuck_panel(&v)
    }

    pub fn dock_panel(&mut self, docked: bool) {
        self.shelling(|sh, cx| sh.dock_panel(cx, docked));
    }

    pub fn panel_offset(&self) -> Option<[f32; 2]> {
        self.shell.panel_offset(&self.view())
    }

    /// Sets the sidebar's width (None is the default), within this window's bounds; `save` writes
    /// it to the preferences now, a drag does that when it ends.
    pub fn set_shell_sidebar_width(&mut self, to: Option<f32>, window: f32, save: bool) {
        self.prefs.shell_sidebar_width =
            to.map(|w| f64::from(crate::features::sidebar::resize::width(Some(f64::from(w)), window).round()));
        if save {
            self.prefs_changed();
        }
    }

    pub fn drag_panel(&mut self, phase: rune::Phase, dx: f32, dy: f32, cancelled: bool) {
        self.shelling(|sh, cx| sh.drag_panel(cx, phase, dx, dy, cancelled));
    }

    pub fn nudge_panel(&mut self, dx: f32, dy: f32) {
        self.shelling(|sh, cx| sh.nudge_panel(cx, dx, dy));
    }

    /// Setup's Harnesses icon, and the panel's Usage link: the page in place of any box.
    pub fn open_harnesses(&mut self, tab: HarnessTab) {
        self.shelling(|sh, cx| sh.open_harnesses(cx, tab));
    }

    pub fn open_home(&mut self) {
        self.shelling(|sh, cx| sh.open_home(cx));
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
        if self.selection.selected().is_some() && !self.on_onboarding_agent() && !self.on_signin() {
            self.shell.set_page(Page::Box);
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
    fn the_managers_shell_shows_on_a_first_run_and_the_flags_and_menu_keep_classic_possible() {
        // First run, and the fallback demo with no preferences file: the defaults.
        let mut s = State::new(vec![hosts::demo()], Prefs::default());
        assert!(s.managers_shell(), "the managers shell is the default");
        s.shell.force_layout(true, false);
        assert!(!s.managers_shell(), "--classic wins for the run");
        s.shell.force_layout(false, true);
        assert!(s.managers_shell(), "--new-shell shows it for the run");
        s.shell.force_layout(false, false);
        s.set_shell_layout(ShellLayout::Classic);
        assert!(!s.managers_shell(), "View > Classic View is the escape hatch");
        assert!(s.prefs.shell_layout_chosen, "and it is a choice");
        s.set_shell_layout(ShellLayout::Managers);
        assert!(s.managers_shell());
    }

    /// A file written before the managers shell was the default says `classic` without anyone
    /// having chosen it: it opens the new shell once; a classic picked afterwards is kept.
    #[test]
    fn an_old_classic_file_opens_the_new_shell_and_a_later_classic_choice_is_kept() {
        let old = Prefs::load_from_bytes(br#"{"shellLayout":"classic"}"#).unwrap();
        let mut s = State::new(vec![hosts::demo()], old);
        assert!(s.managers_shell(), "migrated");
        s.set_shell_layout(ShellLayout::Classic);
        let saved = serde_json::to_vec(&s.prefs).unwrap();
        let reopened = State::new(vec![hosts::demo()], Prefs::load_from_bytes(&saved).unwrap());
        assert!(!reopened.managers_shell(), "the choice made after the migration sticks");
    }

    #[test]
    fn harnesses_are_read_only_while_the_new_shell_shows() {
        let mut s = State::new(vec![hosts::demo()], Prefs::classic());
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

    /// sec3:t7. Home reads each running manager's reports and wakes only while refreshing is on.
    #[test]
    fn home_reads_no_manager_folders_under_manual_refresh_or_paused_details() {
        for (manual, pause_details) in [(false, false), (true, false), (false, true)] {
            let mut s = State::new(vec![hosts::demo()], Prefs::default());
            s.prefs.discobox_refresh_policy.manual = manual;
            s.prefs.discobox_refresh_policy.pause_details = pause_details;
            s.set_shell_layout(ShellLayout::Managers);
            s.jobs.set_inline(true);
            s.connect_all();
            for t in 0..6 {
                s.tick(f64::from(t));
            }
            assert!(s.home_showing());
            let reads = s.manager_files_wake().is_some();
            assert_eq!(reads, !manual && !pause_details, "manual {manual}, paused details {pause_details}");
        }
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
        let d = s.details.current().expect("details of the open box");
        assert!(d.error().is_some(), "the refusal is shown");
        assert!(d.next_execs() >= 300.0, "its terminals are asked again in minutes: {}", d.next_execs());
    }

    #[test]
    fn plus_opens_the_harness_step_of_onboarding_whether_or_not_one_is_ready() {
        let mut s = shell_state();
        s.new_manager();
        assert_eq!(s.shell.page(), Page::Onboarding(crate::features::onboarding::Step::Harness));
        assert!(s.new_box.is_none(), "never a form");
        assert!(s.selection.selected().is_none(), "the step replaces the box");
        s.open_home();
        s.harness.set_configs("demo", Vec::new());
        s.new_manager();
        assert_eq!(s.shell.page(), Page::Onboarding(crate::features::onboarding::Step::Harness));
    }

    #[test]
    fn home_clears_the_selection_and_opening_a_box_leaves_it() {
        let mut s = shell_state();
        assert_eq!(s.shell.page(), Page::Home, "the window opens on Home");
        assert!(s.selection.selected().is_none(), "and a refresh doesn't pick a box for it");
        s.select(crate::app::BoxRef::new("demo", "demo-ui"));
        s.tick(5.0);
        assert_eq!(s.shell.page(), Page::Box);
        s.open_home();
        assert!(s.selection.selected().is_none());
        assert_eq!(s.shell.page(), Page::Home);
        let (rows, generation) = (s.hosts[0].boxes().to_vec(), s.hosts[0].generation());
        s.apply(Msg::Host(crate::jobs::Scope::new("demo", generation), crate::app::HostMsg::Boxes(Ok(rows))), 50.0);
        assert!(s.selection.selected().is_none(), "a refresh doesn't undo Home");
        s.select(crate::app::BoxRef::new("demo", "demo-ui"));
        s.tick(10.0);
        assert_eq!(s.shell.page(), Page::Box);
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
