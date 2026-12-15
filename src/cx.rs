//! What a feature is given to work with: a narrow context instead of the whole `State`.
//!
//! A feature owns its state in a private field of its own and is called as
//! `feature.update(&mut cx, msg)` / `feature.act(&mut cx, action)`. The `Cx` lends it what it may
//! use: the computers (read-only), the job spawner, the preferences (changed only through
//! `patch_prefs`), the notice line and the clock. It can't reach another feature's state. What
//! it needs another feature to do, it asks for with an `Effect`, which `State` applies later, in
//! the order they were asked for.

use crate::api::Api;
use crate::app::{BoxRef, Host, Msg, Presence};
use crate::features::approvals::Approvals;
use crate::features::harness::Harness;
use crate::features::shell::{Page, Shell};
use crate::jobs::{Jobs, Scope, Scoped};
use crate::ledger::Ledger;
use crate::prefs::Prefs;
use std::collections::VecDeque;

/// How many rounds of effects asking for further effects are followed before the rest are
/// dropped (a cycle, rather than a loop that never returns).
pub const DEPTH_LIMIT: usize = 8;

/// A request from one feature that another part of the app carries out.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Read the computer's inventory again.
    RefreshHost(String),
    /// Select a box, as a click on it would.
    SelectBox(BoxRef),
    /// The chooser opened this box: its computer comes into scope and the box is selected.
    OpenChosen(BoxRef),
    /// A box was selected: what follows from that (the shell dialog closes, the tabs are
    /// forgotten, the agent takes the keyboard). `running`: it has a live runtime.
    BoxSelected { target: BoxRef, interactive: bool, changed: bool, running: bool },
    /// The Files pane is hidden.
    HideFiles,
    /// The box stopped: its live view ends.
    EndLiveSelection,
    /// A scheduled read of this computer began (it counts against the computer's reads).
    ReadStarted(String),
    /// Show a page.
    OpenPage(Page),
    /// Nothing is selected, and nothing is attached.
    Deselect,
    /// The box the terminal is attached to, and the terminal takes the keyboard.
    AttachTerminal(BoxRef),
    /// What the box's menu would do (`start`, `archive`, …), as a person asking for it.
    BoxAction(BoxRef, &'static str),
    /// The computer's inventory now has this box (a create the server answered), unless it
    /// already lists it. Dropped when the computer's connection is not the one the answer came on.
    BoxMade { host: String, generation: u64, sandbox: Box<crate::model::Sandbox> },
    /// Opens a step of onboarding in place of any box.
    OpenOnboarding(crate::features::onboarding::Step),
    /// This desktop made the box `id` on the server at `address` (it may later remove it).
    LedgerRecord { address: String, id: String, purpose: crate::ledger::Purpose },
    /// The box `id` on the server at `address` is gone; the ledger drops it.
    LedgerForget { address: String, id: String },
    /// Names and tags a box the server made.
    NameBox { target: BoxRef, name: String, tags: std::collections::BTreeMap<String, String> },
    /// The inventory no longer lists this box (a box a flow removed).
    BoxRemoved { host: String, id: String },
    /// No boxes are ticked in the sidebar.
    ClearBoxSelection,
    /// Reads a harness's configuration and login again, now.
    RereadHarness { host: String, harness: String },
    /// Something the GitHub access flow does.
    Github(crate::features::github::Command),
    /// The computer's approval queue changed (or was confirmed unchanged): box notifications follow.
    ApprovalNotices { host: String, now: f64 },
    /// Archive boxes for a sanctioned automatic reason (see `boxes::Reason`).
    Destroy(crate::features::boxes::Destruction),
    /// A box action went through and the box is no longer one the person has picked in the sidebar.
    Unpick(BoxRef),
    /// A box started: its terminal goes live if it is the one showing.
    GoLiveIfSelected(BoxRef),
    /// A box was purged: it leaves the inventory, the selection and the ticks.
    Purged(BoxRef),
    /// A manager's reports folder was read: its newest report (path and title) is a feed entry
    /// if it wasn't known, and `None` if there is none.
    NewestReport { target: BoxRef, newest: Option<(String, String)> },
    /// The selected box's Files pane opens if it is shut, and shuts if it is open.
    ToggleFiles,
    /// The keyboard goes to the selected box's agent terminal.
    FocusAgent,
    /// A computer's connection was replaced or ended: what hung on the old one (box actions in
    /// flight, a request being answered, terminal reads) is let go.
    HostLink { host: String, disconnected: bool },
    /// A computer's inventory landed or changed: the selection, notifications and Home catch up.
    InventoryRead { host: String, now: f64 },
    /// A box that was just made may hold its repository in the server's cache: see it delivered.
    DeliverSource(crate::features::new_box::Receipt),
    /// A computer's list changed in a way the approvals queue should look at.
    ApprovalsInventory { host: String, now: f64 },
    /// A computer's project is known: notifications can subscribe to it.
    HostProject { host: String, project: String },
    /// A computer's project is another one: no box of the old project stays selected, picked or followed.
    HostProjectChanged(String),
    /// Scope the sidebar to one computer.
    ScopeTo(String),
    /// Computers were dropped from the list: what pointed at them is let go.
    HostsDropped,
    /// Asks for itself again: only for the test of the depth limit.
    #[cfg(test)]
    Cycle,
    /// Asks for itself again after calling something that settles: the nested drain used to
    /// restart the depth, so this one never reached the cut.
    #[cfg(test)]
    NestedCycle,
}

/// Effects waiting to be applied, oldest first, each with how many rounds of effects led to it.
#[derive(Debug, Default)]
pub struct Effects {
    queue: VecDeque<(usize, Effect)>,
    /// Effects dropped for being past the depth limit since `State` last looked.
    dropped: usize,
}

impl Effects {
    fn push(&mut self, depth: usize, effect: Effect) {
        if depth > DEPTH_LIMIT {
            self.dropped += 1;
        } else {
            self.queue.push_back((depth, effect));
        }
    }

    /// The oldest waiting effect and its depth.
    pub fn next(&mut self) -> Option<(usize, Effect)> {
        self.queue.pop_front()
    }

    /// How many were dropped for depth since the last call.
    pub fn take_dropped(&mut self) -> usize {
        std::mem::take(&mut self.dropped)
    }
}

/// What a feature may read of the app, and nothing it may change: the computers in scope, the
/// preferences, and the state of the features it depends on (`shell`, `approvals`, the selection).
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub now: f64,
    pub hosts: &'a [Host],
    /// Changes whenever what a computer lists does.
    pub hosts_revision: u64,
    pub prefs: &'a Prefs,
    /// The window's navigation. Absent while the shell itself is being called (it reads its own
    /// state directly).
    shell: Option<&'a Shell>,
    /// The selected box's Files pane is open.
    pub files_visible: bool,
    /// The approval queue. Absent while the approvals feature itself is being called (it reads its
    /// own state directly).
    approvals: Option<&'a Approvals>,
    pub selected: Option<&'a BoxRef>,
    pub presence: Presence,
    /// What this desktop recorded making.
    pub ledger: &'a Ledger,
    /// The harness checks and sign-in. Absent while the harness feature itself is being called
    /// (it reads its own state directly).
    harness: Option<&'a Harness>,
}

/// The computers the person is looking at: the one in scope, or all.
pub fn scoped_hosts<'a>(hosts: &'a [Host], prefs: &Prefs) -> impl Iterator<Item = &'a Host> + use<'a> {
    let scope = prefs.scope.clone();
    hosts.iter().filter(move |h| scope.as_ref().is_none_or(|s| *s == h.id()))
}

impl<'a> View<'a> {
    /// A view over the parts of the app it shows. A feature root left out (`None`) is the one
    /// being called, which reads its own state directly.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        now: f64,
        hosts: &'a [Host],
        hosts_revision: u64,
        prefs: &'a Prefs,
        shell: Option<&'a Shell>,
        files_visible: bool,
        approvals: Option<&'a Approvals>,
        selected: Option<&'a BoxRef>,
        presence: Presence,
        ledger: &'a Ledger,
        harness: Option<&'a Harness>,
    ) -> View<'a> {
        View { now, hosts, hosts_revision, prefs, shell, files_visible, approvals, selected, presence, ledger, harness }
    }

    pub fn host(&self, id: &str) -> Option<&'a Host> {
        self.hosts.iter().find(|h| h.id() == id)
    }

    pub fn scoped_hosts(&self) -> impl Iterator<Item = &'a Host> + use<'a> {
        scoped_hosts(self.hosts, self.prefs)
    }

    /// The box that is selected, with its computer.
    pub fn selected_box(&self) -> Option<(&'a Host, &'a crate::model::Sandbox)> {
        let r = self.selected?;
        let h = self.host(&r.host)?;
        Some((h, h.find(&r.id)?))
    }

    pub fn find_box(&self, r: &BoxRef) -> Option<&'a crate::model::Sandbox> {
        self.host(&r.host)?.find(&r.id)
    }

    /// How many requests wait on a box.
    pub fn approvals_for_box(&self, host: &str, box_id: &str) -> usize {
        self.approvals.map_or(0, |a| a.count_for_box(host, box_id))
    }

    /// The computer the person is working with: the selected box's, else the one in scope, else the first.
    pub fn active_host(&self) -> Option<&'a Host> {
        self.selected
            .and_then(|r| self.host(&r.host))
            .or_else(|| self.prefs.scope.as_ref().and_then(|s| self.host(s)))
            .or_else(|| self.hosts.first())
    }

    /// The managers shell is showing.
    /// A computer's pending approvals, as last read.
    pub fn approval_items<'h>(
        &self,
        host: &'h str,
    ) -> impl Iterator<Item = &'a crate::features::approvals::Item> + use<'a, 'h> {
        self.approvals.into_iter().flat_map(move |a| a.host_items(host))
    }

    /// What a box is doing, with its pending approvals counted in.
    pub fn box_activity(
        &self,
        host: &str,
        b: &crate::model::Sandbox,
        reachable: bool,
        now: f64,
    ) -> crate::activity::Activity {
        match self.approvals {
            Some(a) => a.box_activity(host, b, reachable, now),
            None => Approvals::default().box_activity(host, b, reachable, now),
        }
    }

    pub fn managers_shell(&self) -> bool {
        self.shell.is_some_and(|s| s.managers_shell(self.prefs))
    }

    pub fn page(&self) -> Page {
        self.shell.map(Shell::page).unwrap_or_default()
    }

    /// A box's name, or its id when it isn't listed.
    pub fn box_title(&self, r: &BoxRef) -> String {
        self.find_box(r).map(|b| b.title().to_string()).unwrap_or_else(|| r.id.clone())
    }

    /// One computer's harnesses, as last read.
    pub fn configs(&self, host: &str) -> Option<&'a crate::features::harness::Harnesses> {
        self.harness?.configs(host)
    }

    pub fn harness_check(&self, host: &str, harness: &str) -> Option<&'a crate::features::harness::Check> {
        self.harness?.check(host, harness)
    }
}

pub struct Cx<'a> {
    pub now: f64,
    hosts: &'a [Host],
    hosts_revision: u64,
    shell: Option<&'a Shell>,
    files_visible: bool,
    approvals: Option<&'a Approvals>,
    selected: Option<&'a BoxRef>,
    presence: Presence,
    ledger: &'a Ledger,
    /// What this call has asked the ledger to record: the ledger as it will be once it is applied.
    fresh: Vec<(String, String, crate::ledger::Purpose)>,
    harness: Option<&'a Harness>,
    prefs: &'a mut Prefs,
    prefs_patched: &'a mut bool,
    jobs: &'a mut Jobs<Msg>,
    notice: &'a mut Option<(String, bool)>,
    effects: &'a mut Effects,
    /// The round of effects this call belongs to (0 for a person's own action).
    depth: usize,
}

impl<'a> Cx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        now: f64,
        hosts: &'a [Host],
        hosts_revision: u64,
        shell: Option<&'a Shell>,
        files_visible: bool,
        approvals: Option<&'a Approvals>,
        selected: Option<&'a BoxRef>,
        presence: Presence,
        ledger: &'a Ledger,
        harness: Option<&'a Harness>,
        prefs: &'a mut Prefs,
        prefs_patched: &'a mut bool,
        jobs: &'a mut Jobs<Msg>,
        notice: &'a mut Option<(String, bool)>,
        effects: &'a mut Effects,
        depth: usize,
    ) -> Cx<'a> {
        Cx {
            now,
            hosts,
            hosts_revision,
            shell,
            files_visible,
            approvals,
            selected,
            presence,
            ledger,
            fresh: Vec::new(),
            harness,
            prefs,
            prefs_patched,
            jobs,
            notice,
            effects,
            depth,
        }
    }

    /// This desktop made box `id` on the server at `address`, for `purpose`: the ledger records it
    /// (the one thing that authorises removing it by itself), and this call already sees it there.
    /// Only for a box whose creation the server just confirmed to this desktop.
    pub fn record_made(&mut self, address: String, id: String, purpose: crate::ledger::Purpose) {
        self.fresh.push((address.clone(), id.clone(), purpose));
        self.emit(Effect::LedgerRecord { address, id, purpose });
    }

    /// Whether the ledger holds (or this call has just been told to hold) the box.
    pub fn recorded(&self, address: &str, id: &str, purpose: crate::ledger::Purpose) -> bool {
        self.ledger.has(address, id, purpose)
            || self.fresh.iter().any(|(a, i, p)| a == address && i == id && *p == purpose)
    }

    /// Everything this call may read, for the code that only reads.
    pub fn view(&self) -> View<'_> {
        View {
            now: self.now,
            hosts: self.hosts,
            hosts_revision: self.hosts_revision,
            prefs: self.prefs,
            shell: self.shell,
            files_visible: self.files_visible,
            approvals: self.approvals,
            selected: self.selected,
            presence: self.presence,
            ledger: self.ledger,
            harness: self.harness,
        }
    }

    pub fn presence(&self) -> Presence {
        self.presence
    }

    pub fn selected(&self) -> Option<&BoxRef> {
        self.selected
    }

    /// A way to deliver a message to the app from any thread.
    pub fn publisher(&self) -> impl Fn(Msg) + Send + Sync + use<> {
        self.jobs.publisher()
    }

    /// Runs a long-lived task; None where jobs run inline (tests).
    pub fn spawn_task(
        &self,
        work: impl std::future::Future<Output = ()> + Send + 'static,
    ) -> Option<crate::jobs::Task> {
        self.jobs.spawn_task(work)
    }

    /// Runs a task whose answer is delivered to the app when it finishes; None where jobs run
    /// inline (tests deliver it at once).
    pub fn spawn_cancellable(
        &mut self,
        work: impl std::future::Future<Output = Msg> + Send + 'static,
    ) -> Option<crate::jobs::Task> {
        self.jobs.spawn_cancellable(work)
    }

    pub fn hosts(&self) -> &[Host] {
        self.hosts
    }

    pub fn host(&self, id: &str) -> Option<&Host> {
        self.hosts.iter().find(|h| h.id() == id)
    }

    /// What to ask the computer `id` and the connection an answer will belong to: only while it is
    /// connected and its project is known.
    pub fn api(&self, id: &str) -> Option<(Api, Scope)> {
        let h = self.host(id).filter(|h| h.connection().is_connected())?;
        Some((h.api()?, Scope::new(h.id().to_owned(), h.generation())))
    }

    pub fn prefs(&self) -> &Prefs {
        self.prefs
    }

    /// Changes the preferences; they are saved shortly after.
    pub fn patch_prefs(&mut self, change: impl FnOnce(&mut Prefs)) {
        change(self.prefs);
        *self.prefs_patched = true;
    }

    /// Changes the preferences without saving them yet: the caller says when, with `prefs_changed`.
    pub fn patch_prefs_unsaved(&mut self, change: impl FnOnce(&mut Prefs)) {
        change(self.prefs);
    }

    /// The preferences were changed (by `patch_prefs_unsaved`): they are saved shortly after.
    pub fn prefs_changed(&mut self) {
        *self.prefs_patched = true;
    }

    /// The one-line notice under the toolbar.
    pub fn notice(&mut self, text: impl Into<String>, is_error: bool) {
        *self.notice = Some((text.into(), is_error));
    }

    /// `notice`, when there is something to say.
    pub fn notice_opt(&mut self, text: Option<String>, is_error: bool) {
        if let Some(text) = text {
            self.notice(text, is_error);
        }
    }

    /// Wakes the UI when a stream (a terminal session) has something to say.
    pub fn stream_waker(&self) -> impl Fn() + Send + Sync + 'static {
        self.jobs.stream_waker()
    }

    /// Runs `work` off the UI thread; its answer is a message the dispatcher delivers.
    pub fn spawn(&mut self, work: impl FnOnce() -> Msg + Send + 'static) {
        self.jobs.spawn(work);
    }

    /// Runs `work` off the UI thread; see `Jobs::spawn_scoped`.
    pub fn spawn_scoped<T: Send + 'static>(
        &mut self,
        scope: Scope,
        attempt: u64,
        work: impl FnOnce() -> T + Send + 'static,
        wrap: fn(Scoped<T>) -> Msg,
    ) {
        self.jobs.spawn_scoped(scope, attempt, work, wrap);
    }

    /// Asks for something another part of the app does. Applied after this call, in order.
    pub fn emit(&mut self, effect: Effect) {
        self.effects.push(self.depth + 1, effect);
    }
}

/// A `Cx` over the parts of a `State` it lends, borrowing only those fields so the caller can
/// still hold `&mut` to a feature's own field beside it.
#[macro_export]
macro_rules! cx {
    ($state:expr) => {
        $crate::cx!(@build $state, &$state.hosts, Some(&$state.harness), Some(&$state.approvals), Some(&$state.shell), $state.selection.selected())
    };
    // For the harness feature's own calls, which hold `&mut` to it: it isn't lent to itself.
    ($state:expr, without_harness) => {
        $crate::cx!(@build $state, &$state.hosts, None, Some(&$state.approvals), Some(&$state.shell), $state.selection.selected())
    };
    // Likewise for the approvals feature.
    ($state:expr, without_approvals) => {
        $crate::cx!(@build $state, &$state.hosts, Some(&$state.harness), None, Some(&$state.shell), $state.selection.selected())
    };
    // Likewise for the shell feature.
    ($state:expr, without_shell) => {
        $crate::cx!(@build $state, &$state.hosts, Some(&$state.harness), Some(&$state.approvals), None, $state.selection.selected())
    };
    // Likewise for the hosts feature: it reads its own list, so the `Cx` lends none.
    ($state:expr, without_hosts) => {
        $crate::cx!(@build $state, &[], Some(&$state.harness), Some(&$state.approvals), Some(&$state.shell), $state.selection.selected())
    };
    // Likewise for the selection feature: it reads its own, so the `Cx` lends none.
    ($state:expr, without_selection) => {
        $crate::cx!(@build $state, &$state.hosts, Some(&$state.harness), Some(&$state.approvals), Some(&$state.shell), None)
    };
    (@build $state:expr, $hosts:expr, $harness:expr, $approvals:expr, $shell:expr, $selected:expr) => {
        $crate::cx::Cx::new(
            $state.now,
            $hosts,
            $state.hosts.revision(),
            $shell,
            $state.files.visible(),
            $approvals,
            $selected,
            $state.window.presence(),
            &$state.ledger,
            $harness,
            &mut $state.prefs,
            &mut $state.prefs_patched,
            &mut $state.jobs,
            &mut $state.notice,
            &mut $state.effects,
            $state.effect_depth,
        )
    };
}

/// A `View` over the parts of a `State` it shows, borrowing only those fields so the caller can
/// still hold `&mut` to a feature's own field beside it.
#[macro_export]
macro_rules! view {
    ($state:expr) => {
        $crate::view!(@build $state, Some(&$state.shell))
    };
    // For the shell feature's own calls, which hold `&mut` to it.
    ($state:expr, without_shell) => {
        $crate::view!(@build $state, None)
    };
    (@build $state:expr, $shell:expr) => {
        $crate::cx::View::new(
            $state.now,
            &$state.hosts,
            $state.hosts.revision(),
            &$state.prefs,
            $shell,
            $state.files.visible(),
            Some(&$state.approvals),
            $state.selection.selected(),
            $state.window.presence(),
            &$state.ledger,
            Some(&$state.harness),
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn cx<'a>(
        shell: &'a Shell,
        approvals: &'a Approvals,
        ledger: &'a Ledger,
        hosts: &'a [Host],
        prefs: &'a mut Prefs,
        patched: &'a mut bool,
        jobs: &'a mut Jobs<Msg>,
        notice: &'a mut Option<(String, bool)>,
        effects: &'a mut Effects,
    ) -> Cx<'a> {
        Cx::new(
            1.0,
            hosts,
            0,
            Some(shell),
            false,
            Some(approvals),
            None,
            Presence::Focused,
            ledger,
            None,
            prefs,
            patched,
            jobs,
            notice,
            effects,
            0,
        )
    }

    #[test]
    fn effects_come_out_in_the_order_they_were_asked_for() {
        let (mut prefs, mut patched, mut jobs, mut notice, mut effects) =
            (Prefs::default(), false, Jobs::<Msg>::new(), None, Effects::default());
        let (shell, approvals) = (Shell::default(), Approvals::default());
        let ledger = Ledger::default();
        let mut cx =
            cx(&shell, &approvals, &ledger, &[], &mut prefs, &mut patched, &mut jobs, &mut notice, &mut effects);
        cx.emit(Effect::RefreshHost("a".into()));
        cx.emit(Effect::SelectBox(BoxRef::new("a", "x")));
        cx.emit(Effect::RefreshHost("b".into()));
        let order: Vec<_> = std::iter::from_fn(|| effects.next().map(|(_, e)| e)).collect();
        assert_eq!(
            order,
            [
                Effect::RefreshHost("a".into()),
                Effect::SelectBox(BoxRef::new("a", "x")),
                Effect::RefreshHost("b".into())
            ]
        );
    }

    #[test]
    fn prefs_change_only_through_patch_and_say_so() {
        let (mut prefs, mut patched, mut jobs, mut notice, mut effects) =
            (Prefs::default(), false, Jobs::<Msg>::new(), None, Effects::default());
        let (shell, approvals) = (Shell::default(), Approvals::default());
        let ledger = Ledger::default();
        let mut cx =
            cx(&shell, &approvals, &ledger, &[], &mut prefs, &mut patched, &mut jobs, &mut notice, &mut effects);
        assert!(cx.host("a").is_none() && cx.api("a").is_none());
        let before = cx.prefs().confirm_shell_close;
        cx.patch_prefs(|p| p.confirm_shell_close = !before);
        cx.notice("saved", false);
        assert_eq!(prefs.confirm_shell_close, !before);
        assert!(patched);
        assert_eq!(notice, Some(("saved".to_owned(), false)));
    }

    #[test]
    fn an_effect_past_the_depth_limit_is_dropped_and_counted() {
        let mut effects = Effects::default();
        effects.push(DEPTH_LIMIT, Effect::RefreshHost("ok".into()));
        effects.push(DEPTH_LIMIT + 1, Effect::RefreshHost("too deep".into()));
        assert_eq!(effects.next().map(|(d, _)| d), Some(DEPTH_LIMIT));
        assert!(effects.next().is_none());
        assert_eq!(effects.take_dropped(), 1);
        assert_eq!(effects.take_dropped(), 0);
    }
}
