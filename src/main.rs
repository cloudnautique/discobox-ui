//! Discobox: the native client for Discobox boxes, on Rune.

// The port is being built toward parity with discobox-ui (docs/PARITY.md): wire models, routes
// and config readers land ahead of the screens that use them. Drop this once parity is reached.
#![allow(dead_code)]

mod activity;
mod api;
mod app;
mod app_icon;
mod client;
mod credentials;
mod cx;
mod desktop;
mod diag;
mod editor;
mod event_inventory;
mod features;
mod files;
mod harness_diff;
mod harness_management;
mod hosts;
mod jobs;
mod keys;
mod ledger;
mod model;
mod net;
mod notifications;
mod port_forward;
mod prefs;
mod read_counts;
mod resources;
mod services;
mod settings;
mod settings_catalog;
mod terminal;
mod theme;
mod ui;
mod usage;
mod window_fit;
mod work;

use app::{Host, State};
use client::{Client, DemoClient, Operation, Request};
use keys::{AppAction, Command, LeaderOutcome};
use prefs::Prefs;
use rune::{App, AppSpec, KeyEvent, MenuItem, PowerEvent, Tx, Waker};
use std::sync::Arc;

fn demo_requested() -> bool {
    std::env::args().any(|a| a == "--demo") || std::env::var_os("DISCOBOX_DEMO").is_some()
}

/// `--name value` or `--name=value`.
fn flag(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let long = format!("--{name}");
    args.iter().enumerate().find_map(|(i, a)| {
        if a == &long { args.get(i + 1).cloned() } else { a.strip_prefix(&format!("{long}=")).map(str::to_string) }
    })
}

/// `--classic` shows the classic window for this run, `--new-shell` the managers shell, whatever
/// `shellLayout` says.
fn shell_flags(s: &mut State) {
    let has = |name: &str| std::env::args().any(|a| a == name);
    s.shell.force_layout(has("--classic"), has("--new-shell"));
}

fn init() -> State {
    if demo_requested() {
        let host = if std::env::args().any(|a| a == "--first-run") {
            hosts::demo_first_run()
        } else if std::env::args().any(|a| a == "--refused") {
            hosts::demo_refused()
        } else {
            hosts::demo()
        };
        let mut s = State::new(vec![host], Prefs::load());
        shell_flags(&mut s);
        s.connect_all();
        return s;
    }
    let path = prefs::path();
    let (prefs, prefs_path, settings_problem) = match Prefs::load_from(&path) {
        Ok(prefs) => (prefs, Some(path), None),
        Err(error) => (Prefs::default(), None, Some(error)),
    };
    let (hosts, mut problems) = hosts::configured(&prefs);
    if let Some(error) = settings_problem {
        problems.insert(0, error);
    }
    let mut s = if hosts.is_empty() { State::new(vec![hosts::demo()], prefs) } else { State::new(hosts, prefs) };
    s.prefs_path = prefs_path;
    s.ledger = ledger::Ledger::open();
    shell_flags(&mut s);
    s.live_terminals = !std::env::args().any(|arg| arg == "--snap" || arg.starts_with("--snap="));
    if !problems.is_empty() {
        s.notice = Some((problems.join(" · "), true));
    }
    s.connect_all();
    s
}

fn flush_prefs_on_exit(s: &mut State, _: &mut Tx) {
    s.flush_prefs();
}

/// `discobox --probe [--server ADDRESS]`: connect as the window would and print what answers.
/// It only reads.
fn probe() -> i32 {
    let prefs = Prefs::load();
    let (hosts, problems) = hosts::configured(&prefs);
    for p in problems {
        eprintln!("warning  {p}");
    }
    let mut status = 0;
    for h in &hosts {
        println!("server   {} ({})", h.address, h.name);
        let project = match h.client.perform(&Request::new(Operation::DefaultProject)) {
            Ok(body) => serde_json::from_slice::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("id").and_then(|i| i.as_str()).map(str::to_string))
                .unwrap_or_else(|| "default".into()),
            Err(e) if e.kind == client::ErrorKind::Unauthorized => {
                println!("project  record refused ({}); using default", e.message);
                "default".into()
            }
            Err(e) => {
                eprintln!("project  {e} [{:?}]", e.kind);
                status = 1;
                continue;
            }
        };
        println!("project  {project}");
        match h
            .client
            .perform(&Request::new(Operation::Sandboxes).project(&project))
            .and_then(|b| client::decode::<model::SandboxList>(Operation::Sandboxes, &b))
        {
            Ok(list) => {
                println!("boxes    {}", list.sandboxes.len());
                for b in &list.sandboxes {
                    println!(
                        "  {:<22} {:<10} {:<40} {}",
                        b.id,
                        b.lifecycle().title(),
                        b.repository().unwrap_or_default(),
                        b.title()
                    );
                }
            }
            Err(e) => {
                eprintln!("boxes    {e} [{:?}]", e.kind);
                status = 1;
            }
        }
    }
    status
}

fn setup(s: &mut State, waker: Waker) {
    if !demo_requested() {
        s.reachability = Some(net::reachability::Reachability::start(waker.clone()));
    }
    s.psycho.set_waker(waker.clone());
    s.jobs.set_waker(waker);
    s.discover_editors(true);
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    static FITTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !FITTED.swap(true, std::sync::atomic::Ordering::Relaxed) && flag("snap").is_none() && flag("scene").is_none() {
        window_fit::apply(tx, (1320.0, 850.0), (1000.0, 650.0));
    }
    let hinted = s.reachability.as_ref().is_some_and(|monitor| monitor.take_hint());
    if hinted {
        s.connection_hint();
    }
    let mut changed = s.tick(now) || hinted;
    changed |= ui::psycho::PsychoUi::poll(s, now, tx);
    if s.take_agent_focus() {
        tx.focus_when_shown(if s.terminal().is_some() { ui::terminal::FOCUS_KEY } else { "pane-agent" }, false);
        changed = true;
    }
    if s.take_terminal_focus() {
        let live = s.terminal().is_some() || s.on_signin() || s.on_onboarding_agent();
        tx.focus_when_shown(if live { ui::terminal::FOCUS_KEY } else { "pane-agent" }, false);
        changed = true;
    }
    if let Some(url) = s.services.take_open_link() {
        let _ = tx.open_url(url.as_str());
    }
    settings::sync(s);
    if let Some(at) = s.next_wake() {
        tx.wake_at(at);
    }
    let title = ui::window_title(s);
    if title != s.title {
        tx.set_title(title.clone());
        s.title = title;
    }
    changed
}

fn route_app_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.new_box.is_some()
        || s.action_sheet().is_some()
        || s.editor_modal()
        || s.extras.tools.is_some()
        || s.shell_dialog.is_some()
    {
        return false;
    }
    let now = s.now;
    // The leader works everywhere but in a text field, where Ctrl-A keeps its own meaning.
    if !tx.text_focused() || s.leader.active() {
        let bindings = s.bindings.clone();
        if tx.key_repeat() && bindings.leader_chord().matches(ev) {
            return true;
        }
        match s.leader.feed(ev, &bindings, now) {
            LeaderOutcome::Pass => {}
            LeaderOutcome::Run(command) => {
                run_command(s, command, tx);
                return true;
            }
            LeaderOutcome::Unknown => {
                s.notice =
                    Some((format!("No command for that key. Press {} ? for the list.", bindings.leader_label()), true));
                return true;
            }
            LeaderOutcome::Literal(byte) => {
                if let Some(slot) = ui::terminal::focused_slot(tx.focused())
                    && let Some(terminal) = s.terminal_mut_in(slot)
                {
                    terminal.send_literal(byte);
                }
                return true;
            }
            LeaderOutcome::Pending | LeaderOutcome::Cancelled | LeaderOutcome::Tab(_) => return true,
        }
    }
    if let Some(action) = s.shortcuts.matching(ev) {
        run_action(s, action, tx);
        return true;
    }
    if keys::fixed_refresh().matches(ev) {
        s.refresh();
        return true;
    }
    if keys::fixed_settings().matches(ev) {
        settings::open(s, None);
        return true;
    }
    if keys::fixed_sidebar().matches(ev) {
        s.toggle_sidebar();
        return true;
    }
    if keys::fixed_panel().matches(ev) && s.panel_available() {
        s.toggle_panel();
        return true;
    }
    false
}

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.files.preview.is_some() {
        return ui::file_preview::key(s, ev, tx);
    }
    if s.new_box.is_some()
        || s.action_sheet().is_some()
        || s.editor_modal()
        || s.extras.tools.is_some()
        || s.shell_dialog.is_some()
    {
        return false;
    }
    if ui::terminal::focused_slot(tx.focused()).is_some_and(|slot| s.terminal_in(slot).is_some()) {
        return false;
    }
    if route_app_key(s, ev, tx) {
        return true;
    }
    if tx.text_focused() {
        return false;
    }
    match ev.key {
        // Files beside the terminal: Esc, outside the terminal, goes back to the terminal alone.
        rune::Key::Escape if s.managers_shell() && s.files.visible && s.chooser.is_none() && !s.commands_open => {
            s.close_files();
            true
        }
        rune::Key::Delete if s.chooser.is_none() && !s.commands_open => ui::actions::open_purge_for_selection(s),
        rune::Key::Up => {
            s.select_relative(-1);
            true
        }
        rune::Key::Down => {
            s.select_relative(1);
            true
        }
        _ => false,
    }
}

fn not_yet(s: &mut State, what: &str) {
    s.notice = Some((format!("{what} isn’t available in this build yet."), false));
}

fn run_action(s: &mut State, action: AppAction, tx: &mut Tx) {
    let _ = tx;
    match action {
        AppAction::NewBox => ui::new_box::open(s, tx),
        AppAction::ToggleShells => s.toggle_shells(),
        AppAction::PreviousTab => s.move_shell_tab(-1),
        AppAction::NextTab => s.move_shell_tab(1),
        AppAction::PreviousPane => s.move_shell_pane(-1),
        AppAction::NextPane => s.move_shell_pane(1),
        AppAction::ToggleInspector => s.toggle_inspector(),
        AppAction::SwitchBox => s.open_chooser(),
        AppAction::Help => s.commands_open = true,
    }
}

fn run_command(s: &mut State, command: Command, tx: &mut Tx) {
    let _ = tx;
    match command {
        Command::Audit => ui::audit_tools::open_audit(s, tx),
        Command::Tools => s.open_tools(),
        Command::Files => s.show_files_tab(),
        Command::PreviousBox => s.select_relative(-1),
        Command::NextBox => s.select_relative(1),
        Command::Refresh => s.refresh(),
        Command::Approvals => s.open_approvals(),
        Command::BoxChooser => s.open_chooser(),
        Command::Help => s.commands_open = true,
        Command::PreviousTerminal => s.move_shell_pane(-1),
        Command::NextTerminal => s.move_shell_pane(1),
        Command::Agent => s.request_agent_focus(),
        Command::Focus => s.toggle_focus_mode(),
        Command::Services => s.toggle_task_services(),
        Command::NewShell => s.new_shell(false),
        Command::Disconnect => {
            if let Some(id) = s.active_host().map(|h| h.id.clone()) {
                s.disconnect(&id);
            }
        }
        other => not_yet(s, other.title()),
    }
}

fn on_focus(s: &mut State, focused: bool, _: &mut Tx) {
    s.set_window_focus(focused);
    if focused {
        s.discover_editors(true);
    }
}

fn on_visibility(s: &mut State, visible: bool, _: &mut Tx) {
    s.set_window_visible(visible);
}

fn on_power(s: &mut State, event: PowerEvent, _: &mut Tx) {
    if let PowerEvent::DidWake { .. } = event {
        s.connection_hint();
    }
}

/// What the main window's demo would send Settings, for its scenes.
fn demo_snapshot() -> settings::Snapshot {
    let mut s = State::new(vec![hosts::demo()], Prefs::default());
    s.hosts.add(Host::new("lab", "Lab", "discobox://d1-lab", false, Arc::new(DemoClient::new(false))));
    s.prefs.saved_connections = vec![prefs::ConnectionProfile {
        name: "Lab".into(),
        endpoint: "discobox://d1-lab".into(),
        ..Default::default()
    }];
    s.jobs.set_inline(true);
    s.connect_all();
    s.disconnect("lab");
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.tick(4.0);
    s.tick(4.0);
    s.settings_snapshot()
}

fn harness_management_scene(w: &mut settings::Settings, review: bool) {
    settings_catalog_scene(w, settings::Tab::Harnesses);
    w.open_harness("demo-harness".into(), "Demo agent".into(), Some("demo-ui".into()));
    w.tick();
    if review {
        w.review_harness();
        w.tick();
        if let Some(m) = &mut w.harness_manager.current {
            m.expanded = Some("change-0".into());
        }
    }
}

fn settings_catalog_scene(w: &mut settings::Settings, tab: settings::Tab) {
    w.jobs.set_inline(true);
    w.load(demo_snapshot());
    w.set_tab(tab);
    w.tick();
}

enum GithubScene {
    /// The card at step 1, with the Owner field.
    Add,
    /// The card at step 2, with Start over.
    StepTwo,
    /// An App left at step 2, in the list with Continue setup.
    Unfinished,
    /// Two Apps can sign in: Connect asks which.
    Choose,
}

/// The GitHub section of Settings ▸ Credentials in the offline demo, which starts with two Apps:
/// yours, ready, and an `acme` org's that GitHub no longer has.
fn github_scene(w: &mut settings::Settings, scene: GithubScene) {
    use crate::features::github::settings::GithubStep;
    settings_catalog_scene(w, settings::Tab::Credentials);
    w.jobs.set_inline(true);
    match scene {
        GithubScene::Add => w.github_step(GithubStep::AddApp),
        GithubScene::StepTwo => {
            w.github_step(GithubStep::AddApp);
            w.github_step(GithubStep::App);
        }
        GithubScene::Unfinished => {
            w.github_step(GithubStep::AddApp);
            w.github_step(GithubStep::App);
            w.github_step(GithubStep::CloseCard);
        }
        GithubScene::Choose => {
            w.github.add_app(prefs::GithubApp {
                client_id: "Iv23demo-lab".into(),
                slug: "acme-lab".into(),
                name: "acme-lab".into(),
                stage: "ready".into(),
                owner: "acme".into(),
                ..Default::default()
            });
            w.github_step(GithubStep::Connect { bot: false });
        }
    }
    w.tick();
    w.jobs.set_inline(false);
}

fn credential_scene(w: &mut settings::Settings, mode: credentials::Mode, edit_routes: bool) {
    settings_catalog_scene(w, settings::Tab::Credentials);
    w.jobs.set_inline(true);
    w.open_credential("demo-token".into(), "GitHub token".into(), mode);
    w.tick();
    if edit_routes {
        w.edit_credential_routes();
    }
    w.jobs.set_inline(false);
}

/// Headless scenes run against the demo with jobs inline, so a snapshot shows data.
fn pool_scene(s: &mut State, network: bool, clear: bool) {
    pool_scene_with(s, network, clear, !network && !clear);
}

/// The Pool resources sheet; `start` wakes the stopped demo box first.
fn pool_scene_with(s: &mut State, network: bool, clear: bool, start: bool) {
    demo_scene(s);
    s.jobs.set_inline(true);
    if start {
        s.box_action(&app::BoxRef::new("demo", "demo-api"), "start", None);
        s.tick(0.0);
        s.notice = None;
    }
    s.open_pool_resources("demo");
    s.tick(0.0);
    if network {
        s.read_pool_network();
        s.tick(0.0);
    }
    if clear {
        s.review_pool_action(true);
    }
    s.jobs.set_inline(false);
}

fn demo_scene(s: &mut State) {
    s.hosts.replace(vec![hosts::demo()]);
    s.prefs = Prefs::default();
    // `DISCOBOX_SNAP_APPEARANCE=light|dark` picks the theme of a `--snap` scene.
    if flag("snap").is_some()
        && let Ok(key) = std::env::var("DISCOBOX_SNAP_APPEARANCE")
    {
        s.prefs.app_appearance = theme::Appearance::from_key(&key);
    }
    s.prefs_path = None;
    s.live_terminals = false;
    s.selected = None;
    s.jobs.set_inline(true);
    s.connect_all();
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.jobs.set_inline(false);
}

/// The managers shell over a sign-in that leads nothing, as this box's own identity is on a real
/// server: harnesses, requests and files are refused.
fn refused_scene(s: &mut State) {
    s.hosts.replace(vec![hosts::demo_refused()]);
    s.own_box = None;
    s.prefs = Prefs::default();
    s.prefs.shell_layout = prefs::ShellLayout::Managers;
    s.prefs.inspector_open = false;
    s.prefs_path = None;
    s.live_terminals = false;
    s.selected = None;
    s.jobs.set_inline(true);
    s.connect_all();
    for t in 0..8 {
        s.tick(f64::from(t));
    }
    s.jobs.set_inline(false);
}

fn new_box_scene(s: &mut State) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.open_new_box();
    s.tick(0.0);
    s.jobs.set_inline(false);
}

/// The demo in the managers shell (docs/design/new-shell), with `box_id` open if given.
fn proposal_scene(s: &mut app::State) {
    managers_scene(s, None);
    s.jobs.set_inline(true);
    s.open_onboarding(features::onboarding::Step::Harness);
    s.run_harness_check("demo", "demo-harness");
    for t in 0..30 {
        s.tick(10.0 + f64::from(t));
    }
    s.start_onboarding();
    for t in 0..8 {
        s.tick(60.0 + f64::from(t) * 5.0);
    }
    let key = s.approvals.rows().find(|r| r.key.id == "demo-onboarding-read").map(|r| r.key.clone());
    if let Some(key) = key {
        s.review_approval_row(key);
        for t in 0..6 {
            s.tick(120.0 + f64::from(t) * 5.0);
        }
        s.answer_approval(false);
        s.close_approvals();
    }
    for t in 0..12 {
        s.tick(160.0 + f64::from(t) * 6.0);
    }
    s.jobs.set_inline(false);
}

fn managers_scene(s: &mut State, box_id: Option<&str>) {
    demo_scene(s);
    s.prefs.shell_layout = prefs::ShellLayout::Managers;
    s.prefs.inspector_open = false;
    s.jobs.set_inline(true);
    if let Some(id) = box_id {
        s.select(app::BoxRef::new("demo", id));
    }
    for _ in 0..8 {
        s.tick(0.0);
    }
    s.jobs.set_inline(false);
}

/// Signing a harness in, `reads` poll intervals after it started.
fn signin_scene(s: &mut State, reads: u32) {
    managers_scene(s, None);
    s.jobs.set_inline(true);
    s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.start_sign_in("demo", "demo-unconfigured");
    for i in 1..=reads {
        s.tick(100.0 + 3.5 * f64::from(i));
    }
    s.jobs.set_inline(false);
}

/// Home, ready and full: requests and a box in error, the manager's report, wakes and workers,
/// what changed while the app ran, and two computers.
/// Home with a repository-scoped GitHub request as the newest, so its card has Allow once and
/// Deny; the other requests still wait behind it.
fn home_card_scene(s: &mut State) {
    home_scene(s);
    s.jobs.set_inline(true);
    let others: Vec<_> = s
        .approvals
        .rows()
        .filter(|r| matches!(r.key.kind.as_str(), "trust" | "apiAccess"))
        .map(|r| r.key.clone())
        .collect();
    for key in others {
        s.review_approval(key);
        s.answer_approval(true);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.approvals.leave_review();
    }
    s.jobs.set_inline(false);
}

fn home_scene(s: &mut State) {
    managers_scene(s, None);
    s.hosts.add(Host::new("lab", "Lab", "discobox://lab", false, Arc::new(DemoClient::new(false))));
    s.jobs.set_inline(true);
    s.connect("lab");
    s.tick(0.0);
    s.tick(0.0);
    // The lab runs plain boxes only, so Home has one manager card.
    if let Some(lab) = s.edit_host_inventory("lab") {
        lab.boxes.retain(|b| !features::managers::is_manager(b) && b.parent_sandbox_id.is_none());
    }
    let now = activity::now();
    s.prefs.home_last_viewed_at = Some(now - 20.0 * 60.0);
    s.open_home();
    s.tick(1.0);
    s.tick(1.0);
    // What the app saw change while it ran, oldest first.
    for (ago, text) in [
        (55.0, "Fix flaky retry test deleted"),
        (40.0, "Review API pagination went to stopped"),
        (30.0, "Nudge reviews over 7 days went to done"),
        (12.0, "Report: Weekly triage"),
        (6.0, "Bump provider SDK created"),
        (2.0, "Triage 4 new issues went to working"),
    ] {
        let id = if text.starts_with("Triage") {
            "demo-worker-triage"
        } else if text.starts_with("Nudge") {
            "demo-worker-reviews"
        } else {
            ""
        };
        if id.is_empty() {
            s.push_home_feed_for_test("demo", text, now - ago * 60.0);
        } else {
            s.push_home_feed_box_for_test("demo", id, text, now - ago * 60.0);
        }
    }
    // Earlier in the day, so the manager's bars have a shape.
    for (hours, id, text) in [
        (3.2, "demo-worker-triage", "Triage 4 new issues went to done"),
        (3.5, "demo-manager", "Report: Review queue"),
        (5.1, "demo-worker-triage", "Triage 4 new issues went to working"),
        (5.4, "demo-worker-reviews", "Nudge reviews over 7 days went to working"),
        (5.8, "demo-worker-reviews", "Nudge reviews over 7 days created"),
        (9.0, "demo-worker-triage", "Triage 4 new issues created"),
        (14.0, "demo-manager", "Report: Weekly triage"),
        (20.5, "demo-worker-reviews", "Nudge reviews over 7 days went to done"),
    ] {
        s.push_home_feed_box_for_test("demo", id, text, now - hours * 3_600.0);
    }
    s.jobs.set_inline(false);
}

/// The manager's box read once: its reports and wakes.
fn read_manager_files(s: &mut State) {
    s.jobs.set_inline(true);
    s.tick(1.0);
    s.tick(1.0);
    s.jobs.set_inline(false);
}

fn manager_page_scene(s: &mut State, tab: crate::features::shell::ManagerTab) {
    managers_scene(s, Some("demo-manager"));
    s.set_manager_tab(tab);
    read_manager_files(s);
}

fn demo_box_scene(s: &mut State, box_id: &str) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.select(app::BoxRef::new("demo", box_id));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.jobs.set_inline(false);
}

fn indicators_scene(s: &mut State) {
    demo_scene(s);
    s.prefs.discobox_refresh_policy.manual = true;
    s.prefs.inspector_open = false;
    s.sidebar.set_mode(app::SidebarMode::Boxes);
    s.edit_host_inventory("demo").unwrap().boxes = serde_json::from_str(
        r#"[
            {"id":"indicator-working","displayName":"Working","runtime":{"state":"ready","runtimeState":"running",
                "agentStatus":{"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"working"}}]}}},
            {"id":"idle","parentSandboxId":"indicator-working","displayName":"Running idle",
                "runtime":{"state":"ready","runtimeState":"running","upgrade":{"available":true}}},
            {"id":"warning","displayName":"Running with a warning",
                "runtime":{"state":"ready","runtimeState":"running","errorMessage":"Optional background setup failed"}},
            {"id":"repairing","displayName":"Repair in progress","runtime":{"state":"failed","displayState":"repairing"}},
            {"id":"failed","parentSandboxId":"indicator-working","displayName":"Needs repair",
                "runtime":{"state":"failed","errorMessage":"Pinned image was removed.","errorReason":"image_unavailable","upgrade":{"available":true}}},
            {"id":"stopped","displayName":"Stopped","runtime":{"state":"ready","runtimeState":"stopped"}},
            {"id":"stale","displayName":"Stale power report",
                "runtime":{"state":"ready","runtimeState":"running","stateReportedAt":"2026-01-01T00:00:00Z"}}
        ]"#,
    )
    .unwrap();
    s.select(app::BoxRef::new("demo", "indicator-working"));
}

fn extras_scene(s: &mut State) {
    demo_box_scene(s, "demo-ui");
    s.jobs.set_inline(true);
}

fn task_scene(s: &mut State) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.open_lead(app::BoxRef::new("demo", "demo-ui"));
    for _ in 0..4 {
        s.tick(0.0);
    }
}

fn service_scene(s: &mut State, open: bool) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.select(app::BoxRef::new("demo", "demo-ui"));
    s.prefs.inspector_open = open;
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.jobs.set_inline(false);
}

fn approval_scene(s: &mut State, id: Option<&str>) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.open_approvals();
    s.tick(0.0);
    let key = s.approvals.rows().find(|item| Some(item.key.id.as_str()) == id).map(|item| item.key.clone());
    if let Some(key) = key {
        s.review_approval(key);
        s.tick(0.0);
    }
    s.jobs.set_inline(false);
}

fn shell_scene(s: &mut State, side_by_side: bool) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.select(app::BoxRef::new("demo", "demo-ui"));
    for _ in 0..3 {
        s.tick(0.0);
    }
    s.open_shell_tab("shell-1");
    s.new_shell(true);
    s.shell_orientation(side_by_side);
    for _ in 0..4 {
        s.tick(1.0);
    }
    s.jobs.set_inline(false);
}

fn files_scene(s: &mut State) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.select(app::BoxRef::new("demo", "demo-ui"));
    s.prefs.inspector_open = false;
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.toggle_files();
    s.tick(0.0);
    s.jobs.set_inline(false);
}

fn file_preview_scene(s: &mut State, name: &str) {
    files_scene(s);
    s.jobs.set_inline(true);
    s.show_file_preview(&format!("/workspace/discobox/{name}"));
    s.tick(0.0);
    s.jobs.set_inline(false);
}

/// `DISCOBOX_IROH_LOG` (off, error, warn, info, debug, trace, or a filter directive) logs the
/// network layer to stderr, as it does for the CLI.
fn init_logging() {
    let Ok(level) = std::env::var("DISCOBOX_IROH_LOG") else { return };
    let level = level.trim();
    if level.is_empty() || level.eq_ignore_ascii_case("off") {
        return;
    }
    if let Ok(filter) = tracing_subscriber::EnvFilter::try_new(level) {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).try_init();
    }
}

/// A key equivalent for a menu item, when the shortcut is one the menu can show.
fn equivalent(spec: &str) -> Option<rune::Shortcut> {
    if spec.trim().is_empty() { None } else { rune::Shortcut::parse_on(spec, rune::KeyPlatform::current()).ok() }
}

fn item(
    title: &str,
    keys: Option<&str>,
    action: impl Fn(&mut State, &mut Tx) + Send + Sync + 'static,
) -> MenuItem<State> {
    let mut it = MenuItem::with_action(title, action).keys_first();
    if let Some(sc) = keys.and_then(equivalent) {
        it = it.key_equivalent(sc);
    }
    it
}

/// The menu bar (UX-SPEC §3.5): native on macOS. Elsewhere the same menus open from the
/// toolbar's menu button ([`app_menu`]).
fn menu_bar(mut app: App<State>) -> App<State> {
    // Native menu bars are macOS-only; elsewhere the toolbar's menu button (`app_menu`) has them.
    if !cfg!(target_os = "macos") {
        return app;
    }
    let prefs = Prefs::load();
    let shortcuts = prefs.shortcuts();
    let keys = |action: AppAction| shortcuts.spec(action);
    app = app.menu_item(item("Settings…", Some("mod+,"), |s, _| settings::open(s, None)).id("settings"));
    let new_box = keys(AppAction::NewBox);
    for it in [
        item("New Box", Some(new_box), |s, tx| run_action(s, AppAction::NewBox, tx)).id("new-box"),
        item("Open Box Link…", None, |s, _| ui::editor::open_link_entry(s)).id("open-box-link"),
        item("Register Box Links", None, |s, _| s.register_box_links()).id("register-box-links"),
        item("Refresh Workspace", Some(keys::REFRESH_SHORTCUT), |s, _| s.refresh()).id("refresh"),
        item("Disconnect Selected Computer", None, |s, tx| run_command(s, Command::Disconnect, tx)).id("disconnect"),
    ] {
        app = app.menu_item(it.menu("File"));
    }
    for a in AppAction::ALL.into_iter().filter(|a| *a != AppAction::Help && *a != AppAction::NewBox) {
        let k = keys(a);
        app = app.menu_item(item(a.title(), Some(k), move |s, tx| run_action(s, a, tx)).id(a.id()).menu("Workspace"));
    }
    app = app.menu_item(MenuItem::separator().menu("Workspace"));
    for c in Command::ALL {
        app = app.menu_item(
            MenuItem::with_action(c.title(), move |s: &mut State, tx: &mut Tx| run_command(s, c, tx))
                .id(format!("leader-{c:?}"))
                .menu("Workspace"),
        );
    }
    app = app
        .menu_item(
            item("New Shell", None, |s, _| s.set_shell_layout(prefs::ShellLayout::Managers))
                .id("new-shell")
                .menu("View"),
        )
        .menu_item(
            item("Classic View", None, |s, _| s.set_shell_layout(prefs::ShellLayout::Classic))
                .id("classic-view")
                .menu("View"),
        )
        .menu_item(item("Pool Resources…", None, |s, _| open_pool_resources(s)).id("pool-resources").menu("View"));
    let help = keys(AppAction::Help);
    app.menu_item(
        item("Workspace Help", Some(help), |s, tx| run_action(s, AppAction::Help, tx)).id("help").menu("Help"),
    )
}

/// View › Pool Resources…: the computer in scope, else the first connected.
fn open_pool_resources(s: &mut State) {
    if let Some(host) = ui::sidebar::pool_target(s) {
        s.open_pool_resources(&host);
    }
}

/// The in-window menu for Windows and Linux: the menu bar's menus from one toolbar button.
pub fn app_menu(s: &State, tx: &mut Tx) {
    use rune::{PopupItem, PopupMenu};
    let entry = |id: String, title: &str, spec: &str| {
        let it = PopupItem::new(id, title);
        match equivalent(spec) {
            Some(k) => it.key_equivalent(k),
            None => it,
        }
    };
    let action = |a: AppAction| entry(format!("action:{}", a.id()), a.title(), s.shortcuts.spec(a));
    let file = PopupMenu::new()
        .item(action(AppAction::NewBox))
        .item(PopupItem::new("open-box-link", "Open Box Link…"))
        .item(PopupItem::new("register-box-links", "Register Box Links"))
        .item(entry("refresh".into(), "Refresh Workspace", keys::REFRESH_SHORTCUT))
        .item(PopupItem::new("disconnect", "Disconnect Selected Computer"));
    let mut workspace = PopupMenu::new();
    for a in AppAction::ALL.into_iter().filter(|a| *a != AppAction::Help && *a != AppAction::NewBox) {
        workspace = workspace.item(action(a));
    }
    workspace = workspace.separator();
    for c in Command::ALL {
        workspace = workspace.item(PopupItem::new(format!("leader:{c:?}"), c.title()));
    }
    let view = PopupMenu::new()
        .item(PopupItem::new("new-shell", "New Shell"))
        .item(PopupItem::new("classic-view", "Classic View"))
        .item(PopupItem::new("pool-resources", "Pool Resources\u{2026}"));
    let menu = PopupMenu::new()
        .submenu("File", file)
        .submenu("View", view)
        .submenu("Workspace", workspace)
        .separator()
        .item(entry("settings".into(), "Settings…", "mod+,"))
        .item(action(AppAction::Help))
        .separator()
        .item(PopupItem::new("quit", "Quit Discobox"));
    tx.popup_menu(menu, if s.managers_shell() { "side-brand" } else { "app-menu" }, |s: &mut State, picked, tx| {
        let Some(id) = picked else { return };
        match id {
            "open-box-link" => ui::editor::open_link_entry(s),
            "register-box-links" => s.register_box_links(),
            "refresh" => s.refresh(),
            "disconnect" => run_command(s, Command::Disconnect, tx),
            "settings" => settings::open(s, None),
            "new-shell" => s.set_shell_layout(prefs::ShellLayout::Managers),
            "classic-view" => s.set_shell_layout(prefs::ShellLayout::Classic),
            "pool-resources" => open_pool_resources(s),
            "quit" => {
                flush_prefs_on_exit(s, tx);
                tx.quit();
            }
            other => {
                if let Some(a) =
                    other.strip_prefix("action:").and_then(|i| AppAction::ALL.into_iter().find(|a| a.id() == i))
                {
                    run_action(s, a, tx);
                } else if let Some(c) =
                    other.strip_prefix("leader:").and_then(|n| Command::ALL.into_iter().find(|c| format!("{c:?}") == n))
                {
                    run_command(s, c, tx);
                }
            }
        }
    });
}

fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--desktop-window") {
        let title = args.next().unwrap_or_else(|| "Discobox".into());
        let port = match args.next().as_deref() {
            Some("demo") => None,
            Some(port) => match port.parse::<u16>() {
                Ok(port) if port != 0 => Some(port),
                _ => std::process::exit(2),
            },
            None => std::process::exit(2),
        };
        if let Err(error) = desktop::run(&title, port) {
            eprintln!("Couldn’t open Desktop: {error}");
            std::process::exit(1);
        }
        return;
    }
    init_logging();
    if std::env::args().any(|a| a == "--probe") {
        std::process::exit(probe());
    }
    rune::url_schemes(editor::SCHEMES);
    if !demo_requested() && flag("snap").is_none() && flag("scene").is_none() && !rune::single_instance(editor::APP_ID)
    {
        return;
    }
    let (sans, mono) = theme::families();
    let spec = AppSpec::<State> {
        min_size: Some((1000.0, 650.0)),
        families: (sans, mono),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        scenes: &[
            ("demo", |s| demo_scene(s)),
            ("shell-sidebar", |s| managers_scene(s, Some("demo-ui"))),
            ("shell-box", |s| managers_scene(s, Some("demo-ui"))),
            ("shell-box-stopped", |s| managers_scene(s, Some("demo-worker-reviews"))),
            ("shell-manager", |s| managers_scene(s, Some("demo-manager"))),
            ("shell-manager-overview", |s| manager_page_scene(s, crate::features::shell::ManagerTab::Overview)),
            ("shell-manager-reports", |s| manager_page_scene(s, crate::features::shell::ManagerTab::Reports)),
            ("shell-manager-jobs", |s| manager_page_scene(s, crate::features::shell::ManagerTab::Jobs)),
            ("shell-panel", |s| {
                managers_scene(s, Some("demo-manager"));
                s.open_panel(crate::features::shell::PanelTab::Overview);
                read_manager_files(s);
            }),
            ("shell-panel-docked", |s| {
                managers_scene(s, Some("demo-manager"));
                s.dock_panel(true);
            }),
            ("shell-files-split", |s| {
                managers_scene(s, Some("demo-ui"));
                s.jobs.set_inline(true);
                s.toggle_files();
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
            ("shell-files-max", |s| {
                managers_scene(s, Some("demo-ui"));
                s.jobs.set_inline(true);
                s.toggle_files();
                s.toggle_files_max();
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
            ("shell-panel-details", |s| {
                managers_scene(s, Some("demo-ui"));
                s.open_panel(crate::features::shell::PanelTab::Details);
            }),
            ("shell-panel-services", |s| {
                managers_scene(s, Some("demo-ui"));
                s.open_panel(crate::features::shell::PanelTab::Services);
            }),
            ("shell-worker-activity", |s| {
                // A worker with something waiting on it, something happening, and a past.
                managers_scene(s, None);
                if let Some(h) = s.edit_host_inventory("demo")
                    && let Some(b) = h.boxes.iter_mut().find(|b| b.id == "demo-ui")
                {
                    b.parent_sandbox_id = Some("demo-manager".into());
                    b.created_at = Some("2026-12-14T08:10:00Z".into());
                    b.meta.get_or_insert_with(Default::default).description =
                        Some("Native macOS workspace: fix the sidebar focus ring and cut a preview build.".into());
                }
                s.select(app::BoxRef::new("demo", "demo-ui"));
                let now = activity::now();
                for (mins, text) in [
                    (4.0, "Native macOS workspace went to working"),
                    (22.0, "Report: Sidebar states"),
                    (65.0, "Native macOS workspace went to idle"),
                    (140.0, "Native macOS workspace created"),
                ] {
                    s.push_home_feed_box_for_test("demo", "demo-ui", text, now - mins * 60.0);
                }
                s.tick(1.0);
            }),
            ("shell-worker-activity-empty", |s| {
                managers_scene(s, None);
                if let Some(h) = s.edit_host_inventory("demo")
                    && let Some(b) = h.boxes.iter_mut().find(|b| b.id == "demo-worker-reviews")
                {
                    b.created_at = None;
                }
                s.select(app::BoxRef::new("demo", "demo-worker-reviews"));
                s.tick(1.0);
            }),
            ("shell-worker-panel", |s| {
                managers_scene(s, Some("demo-worker-triage"));
                s.open_panel(crate::features::shell::PanelTab::Overview);
            }),
            ("shell-archived", |s| {
                managers_scene(s, Some("demo-ui"));
                for id in ["demo-api", "demo-tests"] {
                    s.box_action(&app::BoxRef::new("demo", id), "archive", None);
                }
                for _ in 0..4 {
                    s.tick(1.0);
                }
                s.boxes.set_archived_open(true);
                s.boxes.set_picks(vec![app::BoxRef::new("demo", "demo-api")]);
            }),
            ("shell-purge-two-computers", |s| {
                // Archived boxes on two computers, all ticked: one sheet purges one computer's, and
                // the sidebar says the other's stay ticked.
                managers_scene(s, Some("demo-ui"));
                let client = Arc::new(DemoClient::new(false).without_managers());
                s.hosts.add(Host::new("lab", "Lab", "demo://lab", true, client));
                s.jobs.set_inline(true);
                s.connect_all();
                for _ in 0..8 {
                    s.tick(1.0);
                }
                let boxes: Vec<_> = ["demo", "lab"]
                    .iter()
                    .flat_map(|h| {
                        let ids: Vec<_> = s
                            .host(h)
                            .map(|h| h.boxes.iter().take(2).map(|b| b.id.clone()).collect())
                            .unwrap_or_default();
                        ids.into_iter().map(move |id| app::BoxRef::new(h, &id))
                    })
                    .collect();
                for b in &boxes {
                    s.box_action(b, "archive", None);
                }
                for _ in 0..10 {
                    s.refresh_host("demo");
                    s.refresh_host("lab");
                    s.tick(1.0);
                }
                s.boxes.set_archived_open(true);
                s.boxes.set_picks(boxes);
                ui::psycho::boxes::purge_picked(s);
                s.jobs.set_inline(false);
            }),
            ("shell-lights-and-icons", |s| {
                demo_scene(s);
                s.snap_kit = true;
            }),
            ("shell-signin-waiting", |s| signin_scene(s, 2)),
            ("shell-signin-ready", |s| signin_scene(s, 6)),
            ("shell-home", home_scene),
            ("shell-home-quiet", |s| {
                // Nothing waits: no requests and no box in error, and nothing has changed yet.
                managers_scene(s, None);
                s.hosts.replace(vec![Host::new(
                    "demo",
                    "Demo computer",
                    "demo://",
                    true,
                    Arc::new(DemoClient::new(false)),
                )]);
                s.prefs.discobox_refresh_policy.manual = true;
                s.jobs.set_inline(true);
                s.connect_all();
                for _ in 0..8 {
                    s.tick(0.0);
                }
                if let Some(h) = s.edit_host_inventory("demo") {
                    h.boxes.retain(|b| !b.needs_attention());
                }
                s.open_home();
                s.tick(1.0);
                s.jobs.set_inline(false);
            }),
            ("shell-home-many", home_scene),
            ("shell-home-card", home_card_scene),
            ("shell-home-answered", |s| {
                home_card_scene(s);
                let key = s.approvals.rows().last().map(|r| r.key.clone()).unwrap();
                s.jobs.set_inline(true);
                s.answer_inline(key, false);
                for _ in 0..6 {
                    s.tick(1.0);
                }
                s.jobs.set_inline(false);
            }),
            ("shell-home-narrow", home_scene),
            ("shell-home-first-run", |s| {
                managers_scene(s, None);
                s.open_home();
                // No managers yet, and the harness the demo has is set up: step 1 is done.
                s.hosts
                    .each_edit()
                    .next()
                    .unwrap()
                    .boxes
                    .retain(|b| !features::managers::is_manager(b) && b.parent_sandbox_id.is_none());
            }),
            ("shell-home-none-ready", |s| {
                managers_scene(s, None);
                s.open_home();
                // Managers, but no harness is set up.
                s.set_harness_configs_for_test("demo", Vec::new());
            }),
            ("shell-harness-step", |s| {
                managers_scene(s, None);
                s.open_onboarding(features::onboarding::Step::Harness);
            }),
            ("shell-harness-step-two-computers", |s| {
                // Two computers, a Getting started box already on Lab: the first step names where
                // the manager runs, offers the other computer, and says where the old box is.
                managers_scene(s, None);
                let client = Arc::new(DemoClient::new(false).without_managers());
                s.hosts.add(Host::new("lab", "Lab", "demo://lab", true, client));
                s.jobs.set_inline(true);
                s.connect_all();
                for _ in 0..10 {
                    s.tick(1.0);
                }
                let Some(mut old) = s.host("lab").and_then(|h| h.boxes.iter().find(|b| b.meta.is_some()).cloned())
                else {
                    return;
                };
                old.id = "lab-getting-started".into();
                old.display_name = "Getting started".into();
                if let Some(meta) = old.meta.as_mut() {
                    meta.tags = Some(std::collections::BTreeMap::from([("onboarding".to_owned(), String::new())]));
                }
                if let Some(h) = s.edit_host_inventory("lab") {
                    h.boxes.push(old);
                }
                s.choose_onboarding_computer("demo");
                s.open_onboarding(features::onboarding::Step::Harness);
                s.jobs.set_inline(false);
            }),
            ("shell-onboarding-terminal", |s| {
                managers_scene(s, None);
                s.jobs.set_inline(true);
                s.open_onboarding(features::onboarding::Step::Harness);
                s.run_harness_check("demo", "demo-harness");
                for t in 0..30 {
                    s.tick(10.0 + f64::from(t));
                }
                s.start_onboarding();
                for t in 0..8 {
                    s.tick(60.0 + f64::from(t) * 5.0);
                }
                s.jobs.set_inline(false);
            }),
            ("shell-onboarding-handover", |s| {
                managers_scene(s, None);
                s.jobs.set_inline(true);
                s.open_onboarding(features::onboarding::Step::Harness);
                s.run_harness_check("demo", "demo-harness");
                for t in 0..30 {
                    s.tick(10.0 + f64::from(t));
                }
                s.start_onboarding();
                for t in 0..8 {
                    s.tick(60.0 + f64::from(t) * 5.0);
                }
                s.jobs.set_inline(false);
                // What the agent wrote, as the app reads it (set after the last read).
                s.onboarding.set_proposal(features::onboarding::Proposal::parse(
                    r#"{"name":"terraform-manager","repo":"acme/terraform-provider-acme","watch":["acme/terraform-provider-acme","acme/terraform-docs"],"self":"you/terraform-manager","policies":26,"files":["manager.yaml","roles/manager-request.json","roles/github-create-repo.json","roles/github-push.json","README.md",".agents/skills/github/SKILL.md"],"ready":false}"#,
                ));
                s.onboarding.set_drafts(features::onboarding::Drafts {
                    yaml: Some("owner: acme\ncoOwners: []\nrepos:\n  - name: acme/terraform-provider-acme\n    defaultBranch: main\n  - name: acme/terraform-docs\n    defaultBranch: main\n  - name: you/terraform-manager\n    defaultBranch: main\n    private: true\ngithub:\n  forkOwner: acme-bot\n".into()),
                    diff: Some("-owner: you\n+owner: acme\n-  forkOwner: you-bot\n+  forkOwner: acme-bot\n".into()),
                });
            }),
            ("shell-pool-resources", |s| {
                managers_scene(s, None);
                s.jobs.set_inline(true);
                s.open_pool_resources("demo");
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
            ("shell-sidebar-collapsed", |s| {
                managers_scene(s, Some("demo-ui"));
                s.toggle_sidebar_section("boxes");
                s.toggle_sidebar_section("workers:demo/demo-manager");
            }),
            ("shell-sidebar-managers-collapsed", |s| {
                managers_scene(s, Some("demo-ui"));
                s.toggle_sidebar_section("managers");
            }),
            ("shell-onboarding-stopped", |s| {
                managers_scene(s, None);
                s.jobs.set_inline(true);
                s.open_onboarding(features::onboarding::Step::Harness);
                s.run_harness_check("demo", "demo-harness");
                for t in 0..30 {
                    s.tick(10.0 + f64::from(t));
                }
                s.start_onboarding();
                for t in 0..8 {
                    s.tick(60.0 + f64::from(t) * 5.0);
                }
                s.jobs.set_inline(false);
                if let Some(agent) = s.onboarding.agent().clone() {
                    for h in s.hosts.each_edit() {
                        for b in h.boxes.iter_mut().filter(|b| b.id == agent.id) {
                            b.runtime.display_state = Some("stopped".into());
                            b.runtime.runtime_state = Some("stopped".into());
                        }
                    }
                }
            }),
            ("shell-onboarding-proposal", |s| {
                proposal_scene(s);
            }),
            ("shell-proposal-sheet", proposal_scene),
            ("shell-proposal-needs-you", |s| {
                proposal_scene(s);
                s.dismiss_proposal_sheet();
                s.open_home();
            }),
            ("shell-onboarding-github", |s| {
                proposal_scene(s);
                s.github.set_secrets(vec![("demo-github".into(), "github-acme".into())], false);
                s.act_github(crate::features::github::GithubAction::Choose { choice: "paste".into() });
                s.github.set_token("ghp_demo_token_value");
            }),
            ("shell-onboarding-github-existing", |s| {
                proposal_scene(s);
                s.github.set_secrets(vec![("demo-github".into(), "github-acme".into())], false);
                s.act_github(crate::features::github::GithubAction::Choose { choice: "demo-github".into() });
            }),
            ("shell-onboarding-github-given", |s| {
                proposal_scene(s);
                s.jobs.set_inline(true);
                s.github.set_secrets(vec![("demo-github".into(), "github-acme".into())], false);
                s.act_github(crate::features::github::GithubAction::Choose { choice: "demo-github".into() });
                s.create_proposed_manager();
                for t in 0..8 {
                    s.tick(300.0 + f64::from(t) * 6.0);
                }
                s.jobs.set_inline(false);
            }),
            ("shell-harnesses-resume", |s| {
                managers_scene(s, None);
                s.jobs.set_inline(true);
                s.open_onboarding(features::onboarding::Step::Harness);
                s.run_harness_check("demo", "demo-harness");
                for t in 0..30 {
                    s.tick(10.0 + f64::from(t));
                }
                s.start_onboarding();
                for t in 0..8 {
                    s.tick(60.0 + f64::from(t) * 5.0);
                }
                s.jobs.set_inline(false);
                s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
            }),
            ("shell-onboarding-created", |s| {
                managers_scene(s, None);
                s.jobs.set_inline(true);
                s.open_onboarding(features::onboarding::Step::Harness);
                s.run_harness_check("demo", "demo-harness");
                for t in 0..30 {
                    s.tick(10.0 + f64::from(t));
                }
                s.start_onboarding();
                for t in 0..8 {
                    s.tick(60.0 + f64::from(t) * 5.0);
                }
                let key = s.approvals.rows().find(|r| r.key.id == "demo-onboarding-read").map(|r| r.key.clone());
                if let Some(key) = key {
                    s.review_approval_row(key);
                    for t in 0..6 {
                        s.tick(120.0 + f64::from(t) * 5.0);
                    }
                    s.answer_approval(false);
                    s.close_approvals();
                }
                for t in 0..12 {
                    s.tick(160.0 + f64::from(t) * 6.0);
                }
                s.create_proposed_manager();
                for t in 0..4 {
                    s.tick(300.0 + f64::from(t) * 6.0);
                }
                s.jobs.set_inline(false);
            }),
            ("shell-refused-home", |s| {
                refused_scene(s);
                s.open_home();
            }),
            ("shell-refused-manager", |s| {
                refused_scene(s);
                s.select(app::BoxRef::new("demo", "demo-manager"));
                s.set_manager_tab(crate::features::shell::ManagerTab::Overview);
                read_manager_files(s);
            }),
            ("shell-refused-files", |s| {
                refused_scene(s);
                s.select(app::BoxRef::new("demo", "demo-manager"));
                s.set_manager_tab(crate::features::shell::ManagerTab::Files);
                s.jobs.set_inline(true);
                for t in 0..4 {
                    s.tick(40.0 + f64::from(t));
                }
                s.jobs.set_inline(false);
            }),
            ("shell-refused-box", |s| {
                refused_scene(s);
                s.select(app::BoxRef::new("demo", "demo-ui"));
                s.jobs.set_inline(true);
                for t in 0..4 {
                    s.tick(40.0 + f64::from(t));
                }
                s.jobs.set_inline(false);
            }),
            ("shell-own-box", |s| {
                refused_scene(s);
                s.own_box = Some("demo-ui".into());
                s.select(app::BoxRef::new("demo", "demo-ui"));
                s.jobs.set_inline(true);
                for t in 0..4 {
                    s.tick(40.0 + f64::from(t));
                }
                s.jobs.set_inline(false);
            }),
            ("shell-refused-usage", |s| {
                refused_scene(s);
                s.open_harnesses(crate::features::shell::HarnessTab::Usage);
            }),
            ("shell-harnesses", |s| {
                managers_scene(s, None);
                s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
            }),
            ("shell-usage", |s| {
                managers_scene(s, None);
                // Both harnesses' readings, read a few polls apart.
                s.jobs.set_inline(true);
                for t in 0..6 {
                    s.tick(5.0 + f64::from(t) * 25.0);
                }
                s.jobs.set_inline(false);
                s.open_harnesses(crate::features::shell::HarnessTab::Usage);
            }),
            ("shell-harness-check", |s| {
                managers_scene(s, None);
                s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
                // Two steps in, the third running; never reaches the server.
                s.jobs.set_inline(true);
                s.run_harness_check("demo", "demo-harness");
                for t in 0..2 {
                    s.tick(10.0 + f64::from(t));
                }
                s.jobs.set_inline(false);
            }),
            ("terminal", |s| {
                demo_box_scene(s, "demo-ui");
                if let Some(term) = s.terminal_mut() {
                    term.select_demo_title_scene();
                }
            }),
            ("terminal-history", |s| {
                demo_box_scene(s, "demo-ui");
                if let Some(term) = s.terminal_mut() {
                    for line in 1..=120 {
                        term.output(format!("Build log · line {line:03}\r\n").as_bytes());
                    }
                    term.scroll(rune::WheelEvent::new(0.0, 84.0 * terminal::CELL_HEIGHT).precise(true));
                }
            }),
            ("terminal-connecting", |s| {
                demo_box_scene(s, "demo-ui");
                s.terminal_scene(client::attach::Status::Connecting);
            }),
            ("terminal-reconnecting", |s| {
                demo_box_scene(s, "demo-ui");
                s.terminal_scene(client::attach::Status::Reconnecting("The terminal connection closed".into()));
            }),
            ("terminal-disconnected", |s| {
                demo_box_scene(s, "demo-ui");
                s.terminal_scene(client::attach::Status::Disconnected("The terminal connection closed".into()));
            }),
            ("terminal-stalled", |s| {
                demo_box_scene(s, "demo-ui");
                s.terminal_scene(client::attach::Status::Stalled);
            }),
            ("terminal-previous", |s| {
                demo_box_scene(s, "demo-ui");
                s.terminal_scene(client::attach::Status::Disconnected(String::new()));
                s.previous_terminal_open = Some(app::terminal::Slot::Workspace);
            }),
            ("terminal-saved", |s| {
                demo_box_scene(s, "demo-ui");
                if let Some(details) = &s.details {
                    let mut execs = details.execs.clone();
                    for exec in &mut execs {
                        exec.status = "exited".into();
                    }
                    s.jobs.set_inline(true);
                    s.apply(details.demo_exec_snapshot(execs), s.now);
                    s.tick(s.now);
                    s.jobs.set_inline(false);
                }
            }),
            ("desktop", |s| service_scene(s, true)),
            ("indicators", indicators_scene),
            ("indicators-chooser", |s| {
                indicators_scene(s);
                s.open_chooser();
            }),
            ("indicators-tasks", |s| {
                indicators_scene(s);
                s.sidebar.set_mode(app::SidebarMode::Inbox);
                s.open_lead(app::BoxRef::new("demo", "indicator-working"));
            }),
            ("services", |s| service_scene(s, true)),
            ("service-rail", |s| service_scene(s, false)),
            ("services-light", |s| {
                service_scene(s, true);
                s.prefs.app_appearance = theme::Appearance::Light;
            }),
            ("inspector-box", |s| {
                service_scene(s, true);
                s.prefs.inspector_section = "box".into();
            }),
            ("inspector-tags", |s| {
                service_scene(s, true);
                s.prefs.inspector_section = "tags".into();
            }),
            ("approvals", |s| approval_scene(s, None)),
            ("approval-review", |s| approval_scene(s, Some("demo-request"))),
            ("approval-scoped", |s| approval_scene(s, Some("demo-scoped"))),
            ("approval-trust", |s| approval_scene(s, Some("demo-trust"))),
            ("approval-consent", |s| approval_scene(s, Some("demo-consent"))),
            ("files", files_scene),
            ("file-preview-markdown", |s| file_preview_scene(s, "Preview.md")),
            ("file-preview-code", |s| file_preview_scene(s, "preview.rs")),
            ("file-preview-image", |s| file_preview_scene(s, "Discobox.png")),
            ("file-preview-unsupported", |s| file_preview_scene(s, "preview.bin")),
            ("files-conflict", |s| {
                files_scene(s);
                s.files.conflict = Some(files::Conflict::demo());
            }),
            ("usage", |s| {
                demo_scene(s);
                s.usage.show_details = true;
            }),
            ("dark", |s| {
                demo_scene(s);
                s.prefs.app_appearance = theme::Appearance::Dark;
            }),
            ("light", |s| {
                demo_scene(s);
                s.prefs.app_appearance = theme::Appearance::Light;
            }),
            ("chooser", |s| {
                demo_scene(s);
                s.open_chooser();
            }),
            ("new-box", new_box_scene),
            ("new-box-long-prompt", |s| {
                new_box_scene(s);
                let prompt = &mut s.new_box.as_mut().unwrap().prompt;
                prompt.replace_text(
                    "Review the workspace setup and trace how the application loads its settings. Update the setup guide with the steps a new contributor needs to run the demo locally. "
                        .repeat(8),
                );
            }),
            ("new-box-blocked", |s| {
                new_box_scene(s);
                s.new_box.as_mut().unwrap().pool = "remote".into();
            }),
            ("new-box-secrets", |s| {
                new_box_scene(s);
                let d = s.new_box.as_mut().unwrap();
                d.show_secrets = true;
                for (name, host) in [("OBOT_MCP_TOKEN", "mcp.example.com"), ("", "")] {
                    d.add_secret();
                    let item = d.secrets.last_mut().unwrap();
                    item.environment = rune::TextEdit::new(name);
                    item.host = rune::TextEdit::new(host);
                }
                d.secrets[0].token = rune::TextEdit::new("fixture-token");
            }),
            ("new-box-details", |s| {
                new_box_scene(s);
                let d = s.new_box.as_mut().unwrap();
                d.show_resources = true;
                d.manager = app::new_box::ManagerAccess::On;
                d.error = Some("The selected pool is no longer accepting boxes.".into());
            }),
            ("new-box-creating", |s| {
                new_box_scene(s);
                let d = s.new_box.as_mut().unwrap();
                d.prompt = rune::TextEdit::new("Review the new layout.");
                d.creating = true;
            }),
            ("box-rename", |s| {
                demo_scene(s);
                let target = app::BoxRef::new("demo", "demo-ui");
                s.select(target.clone());
                s.open_box_action(features::boxes::Action::Rename, vec![target]);
            }),
            ("bulk-archive", |s| {
                demo_scene(s);
                s.sidebar.set_mode(app::SidebarMode::Boxes);
                let targets = vec![app::BoxRef::new("demo", "demo-ui"), app::BoxRef::new("demo", "demo-api")];
                s.box_selection = targets.clone();
                s.open_box_action(features::boxes::Action::Archive, targets);
            }),
            ("bulk-purge", |s| {
                demo_scene(s);
                s.sidebar.set_mode(app::SidebarMode::Boxes);
                s.jobs.set_inline(true);
                let targets = vec![app::BoxRef::new("demo", "demo-ui"), app::BoxRef::new("demo", "demo-api")];
                for target in &targets {
                    s.box_action(target, "archive", None);
                }
                for _ in 0..4 {
                    s.tick(1.0);
                }
                s.sidebar.set_filter(app::ActivityFilter::Archived);
                s.box_selection = targets.clone();
                s.open_box_action(features::boxes::Action::Purge, targets);
                s.jobs.set_inline(false);
            }),
            ("task-rail", |s| {
                task_scene(s);
                s.jobs.set_inline(false);
            }),
            ("task-rail-links", |s| {
                // Issue and pull request links, an idle and a working task, and a failed one.
                demo_scene(s);
                s.jobs.set_inline(true);
                let running = |program: serde_json::Value| {
                    serde_json::json!({"state": "ready", "runtimeState": "running", "agentStatus": {"sessions":
                        [{"primary": true, "execStatus": "running", "programStatus": program}]}})
                };
                let tasks = [
                    (
                        "task-working",
                        "Implement pagination",
                        serde_json::json!({"repo": "acme/discobox", "issue": "12", "pr": "18", "job": "implement"}),
                        running(serde_json::json!({"state": "working", "msg": "Writing the cursor tests"})),
                    ),
                    (
                        "task-idle",
                        "Update the docs",
                        serde_json::json!({"repo": "acme/discobox", "pr": "21"}),
                        running(serde_json::json!({"state": "idle"})),
                    ),
                    (
                        "task-failed",
                        "Bump the toolchain",
                        serde_json::json!({"repo": "acme/discobox", "pr": "22"}),
                        serde_json::json!({"state": "failed", "errorMessage": "Source delivery needs attention."}),
                    ),
                ];
                if let Some(host) = s.edit_host_inventory("demo") {
                    for (id, name, tags, runtime) in tasks {
                        let task = serde_json::json!({"id": id, "projectId": "demo", "parentSandboxId": "demo-ui", "displayName": name,
                            "runtime": runtime, "meta": {"tags": tags}, "poolId": "local"});
                        host.boxes.push(serde_json::from_value(task).expect("a demo task"));
                    }
                }
                s.open_lead(app::BoxRef::new("demo", "demo-ui"));
                for _ in 0..4 {
                    s.tick(0.0);
                }
                s.jobs.set_inline(false);
            }),
            ("task-approval", |s| {
                task_scene(s);
                let client = client::DemoClient::new(false);
                client.set_worker_approval_pending(true);
                s.hosts.each_edit().next().unwrap().client = std::sync::Arc::new(client);
                s.refresh_approvals();
                s.open_task(app::BoxRef::new("demo", "demo-api"));
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
            ("task-terminal", |s| {
                task_scene(s);
                s.open_task(app::BoxRef::new("demo", "demo-api"));
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
            ("task-live-terminal", |s| {
                task_scene(s);
                let child = app::BoxRef::new("demo", "demo-api");
                s.box_action(&child, "start", None);
                for _ in 0..4 {
                    s.tick(1.0);
                }
                s.open_task(child);
                s.tick(1.0);
                s.jobs.set_inline(false);
            }),
            ("task-files", |s| {
                task_scene(s);
                let child = app::BoxRef::new("demo", "demo-api");
                s.box_action(&child, "start", None);
                for _ in 0..4 {
                    s.tick(1.0);
                }
                s.open_task(child);
                s.pick_task_tab(app::task_rail::Tab::Files);
                for _ in 0..4 {
                    s.tick(1.0);
                }
                s.jobs.set_inline(false);
            }),
            ("task-services", |s| {
                task_scene(s);
                let child = app::BoxRef::new("demo", "demo-api");
                s.box_action(&child, "start", None);
                for _ in 0..4 {
                    s.tick(1.0);
                }
                s.open_task(child);
                s.pick_task_tab(app::task_rail::Tab::Services);
                for _ in 0..4 {
                    s.tick(1.0);
                }
                s.jobs.set_inline(false);
            }),
            ("task-network", |s| {
                task_scene(s);
                s.toggle_task_services();
                for _ in 0..4 {
                    s.tick(0.0);
                }
                s.jobs.set_inline(false);
            }),
            ("task-changes", |s| {
                task_scene(s);
                let child = app::BoxRef::new("demo", "demo-api");
                s.box_action(&child, "start", None);
                for _ in 0..4 {
                    s.tick(1.0);
                }
                s.open_task(child);
                s.pick_task_tab(app::task_rail::Tab::Changes);
                for _ in 0..4 {
                    s.tick(1.0);
                }
                s.jobs.set_inline(false);
            }),
            ("editor-ssh", |s| {
                demo_scene(s);
                s.select(app::BoxRef::new("demo", "demo-ui"));
                s.demo_editor_confirmation(app::editor::Stage::Ssh);
            }),
            ("editor-error", |s| {
                demo_scene(s);
                s.select(app::BoxRef::new("demo", "demo-ui"));
                s.demo_editor_confirmation(app::editor::Stage::Error(
                    editor::format_cli_failure(
                        editor::Editor::VSCode,
                        std::path::Path::new("/usr/local/bin/discobox"),
                        &[std::path::PathBuf::from("/opt/homebrew/bin/discobox")],
                        Some("client version v0.19.0"),
                        "decode response: decode SandboxRuntime: unexpected field \"startedFrom\"\na command goes after --: discobox tools vscode -- discobox:///demo-ui",
                    ),
                ));
            }),
            ("box-link", |s| {
                demo_scene(s);
                ui::editor::open_link_entry(s);
            }),
            ("box-link-stopped", |s| {
                demo_scene(s);
                s.jobs.set_inline(true);
                s.receive_box_link("discobox:///demo-api");
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
            ("audit", |s| {
                extras_scene(s);
                s.open_audit();
                s.tick(0.0);
                s.read_audit_body(app::audit_tools::Part::Response);
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
            ("tools", |s| {
                extras_scene(s);
                s.open_tools();
                s.tick(0.0);
                s.extras.tools.as_mut().unwrap().advanced = true;
                s.jobs.set_inline(false);
            }),
            ("tool-session", |s| {
                extras_scene(s);
                s.open_tools();
                s.tick(0.0);
                s.launch_tool(Some("ai.discobox.diff"), false);
                s.tick(0.0);
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
            ("shells-stacked", |s| shell_scene(s, false)),
            ("shells-side-by-side", |s| shell_scene(s, true)),
            ("shell-close", |s| {
                shell_scene(s, false);
                s.request_shell_close("shell-2");
            }),
            ("shell-rename", |s| {
                shell_scene(s, false);
                s.request_shell_rename("shell-2");
            }),
            ("pool-resources", |s| pool_scene(s, false, false)),
            ("pool-resources-stopped", |s| pool_scene_with(s, false, false, false)),
            ("pool-resources-crowded", |s| {
                pool_scene_with(s, false, false, false);
                let (pools, boxes) = app::pool_resources::crowded_pool();
                s.answer_pool_read(pools, boxes);
            }),
            ("pool-resources-crowded-warnings", |s| {
                pool_scene_with(s, false, false, false);
                let (pools, boxes) = app::pool_resources::crowded_pool_with_warnings();
                s.answer_pool_read(pools, boxes);
            }),
            ("pool-network", |s| pool_scene(s, true, false)),
            ("pool-clear", |s| pool_scene(s, false, true)),
            ("stopped", |s| {
                demo_box_scene(s, "demo-api");
            }),
            ("stopped-without-snapshot", |s| {
                demo_box_scene(s, "demo-api");
                if let Some(details) = &mut s.details {
                    details.screen = None;
                    details.screen_error = Some("No saved terminal screen".into());
                }
            }),
            ("commands", |s| {
                demo_scene(s);
                s.commands_open = true;
            }),
            ("archived", |s| {
                demo_scene(s);
                s.sidebar.set_filter(app::ActivityFilter::Archived);
            }),
            ("parents", |s| {
                demo_scene(s);
                s.prefs.box_grouping = prefs::Grouping::Parent;
            }),
            ("two-computers", |s| {
                demo_scene(s);
                s.hosts.add(Host::new("lab", "Lab", "discobox://lab", false, Arc::new(DemoClient::new(false))));
                s.jobs.set_inline(true);
                s.connect("lab");
                s.tick(0.0);
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
            ("key-store-failed", |s| {
                demo_scene(s);
                struct Locked;
                impl Client for Locked {
                    fn perform(&self, _: &Request) -> client::Result<Vec<u8>> {
                        Err(client::ClientError::new(
                            "Could not access the Discobox identity in the OS secure store: User interaction is not allowed",
                        )
                        .step(net::diagnosis::Step::KeyRead))
                    }
                }
                s.hosts.add(Host::new("lab", "Lab", "discobox://d1-dtztd73", false, Arc::new(Locked)));
                s.jobs.set_inline(true);
                s.connect("lab");
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
            ("recovering", |s| {
                demo_scene(s);
                struct Down;
                impl Client for Down {
                    fn perform(&self, _: &Request) -> client::Result<Vec<u8>> {
                        Err(client::ClientError::new(
                            "Couldn’t reach d1-dtztd73 over iroh: no answer within 30 seconds",
                        )
                        .kind(client::ErrorKind::Transport))
                    }
                }
                s.hosts.add(Host::new("lab", "Lab", "discobox://lab", false, Arc::new(Down)));
                s.jobs.set_inline(true);
                s.connect("lab");
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
        ],
        ..AppSpec::new("Discobox", (1320.0, 850.0), init, ui::view)
    };
    rune::text::add_font(theme::JETBRAINS_MONO);
    let mut app = menu_bar(
        App::new(spec)
            .app_id(editor::APP_ID)
            // Keep Linux trackpad scrolling 1:1, as before Rune added synthetic momentum.
            .trackpad_momentum(false)
            .on_open_url(|s, raw, _| s.receive_box_link(raw))
            .on_focus(on_focus)
            .on_visibility(on_visibility)
            .on_power(on_power)
            .on_close(flush_prefs_on_exit)
            .on_quit(flush_prefs_on_exit)
            .on_popup_menu(|s: &mut State, req, _| s.popup = Some(req)),
    );
    let main_handle = app.handle();
    editor::install(main_handle.clone());
    let mut window = rune::WindowSpec::new(
        "settings",
        AppSpec::<settings::Settings> {
            min_size: Some((560.0, 480.0)),
            families: (sans, mono),
            setup: Some(settings::setup),
            poll: Some(settings::poll),
            on_key: Some(settings::on_key),
            scenes: &[
                ("notifications", |w| w.tab = settings::Tab::Notifications),
                ("connections", |w| {
                    w.load(demo_snapshot());
                    w.tab = settings::Tab::Connections;
                }),
                ("editor", |w| {
                    w.load(demo_snapshot());
                    w.tab = settings::Tab::Connections;
                    w.edit(None);
                    if let Some(e) = &mut w.editor {
                        e.enrollment = true;
                        e.advanced = true;
                        e.peer_id = Some("d1-abcdefg-hijkmnp-qrstvwx-yz01234-56789ab-cdefghj-kmnpqrs-tvwxyz0".into());
                    }
                }),
                ("diagnostics", |w| {
                    w.load(demo_snapshot());
                    w.tab = settings::Tab::Diagnostics;
                }),
                ("harnesses", |w| settings_catalog_scene(w, settings::Tab::Harnesses)),
                ("credentials", |w| settings_catalog_scene(w, settings::Tab::Credentials)),
                ("github-add-app", |w| github_scene(w, GithubScene::Add)),
                ("github-app-step-two", |w| github_scene(w, GithubScene::StepTwo)),
                ("github-app-unfinished", |w| github_scene(w, GithubScene::Unfinished)),
                ("github-choose-app", |w| github_scene(w, GithubScene::Choose)),
                ("credential-details", |w| credential_scene(w, credentials::Mode::Details, false)),
                ("credential-routes", |w| credential_scene(w, credentials::Mode::Details, true)),
                ("credential-rotate", |w| credential_scene(w, credentials::Mode::Rotate, false)),
                ("keybindings", |w| {
                    w.tab = settings::Tab::Keybindings;
                    w.shortcut_drafts[0].1 = rune::TextEdit::new("shift+q");
                }),
            ],
            ..AppSpec::new("Settings", (640.0, 680.0), settings::init, ui::settings::view)
        },
    )
    .trackpad_momentum(false)
    .on_popup_menu(|w: &mut settings::Settings, req, _| w.popup = Some(req));
    window.options.visible = false;
    let (settings_handle, _) = app.window(window);
    settings::install(main_handle, settings_handle);
    let mut harness_window = rune::WindowSpec::new(
        "harness",
        AppSpec::<settings::Settings> {
            min_size: Some((560.0, 480.0)),
            families: (sans, mono),
            setup: Some(settings::setup),
            poll: Some(settings::poll),
            on_key: Some(settings::on_key),
            scenes: &[
                ("harness-management", |w| harness_management_scene(w, false)),
                ("harness-review", |w| harness_management_scene(w, true)),
            ],
            ..AppSpec::new(
                "Harness",
                (760.0, 700.0),
                || {
                    let mut w = settings::init();
                    w.is_harness_window = true;
                    w
                },
                ui::settings::harness::window,
            )
        },
    )
    .trackpad_momentum(false)
    .on_popup_menu(|w: &mut settings::Settings, req, _| w.popup = Some(req));
    harness_window.options.visible = false;
    let (harness_handle, _) = app.window(harness_window);
    settings::install_harness_window(harness_handle);
    if let Err(error) = app_icon::install() {
        eprintln!("Couldn’t set the Discobox icon: {error}");
    }
    app.run();
}
