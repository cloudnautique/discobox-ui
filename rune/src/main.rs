//! Discobox: the native client for Discobox boxes, on Rune.

// The port is being built toward parity with discobox-ui (docs/PARITY.md): wire models, routes
// and config readers land ahead of the screens that use them. Drop this once parity is reached.
#![allow(dead_code)]

mod app;
mod client;
mod hosts;
mod jobs;
mod keys;
mod model;
mod net;
mod prefs;
mod settings;
mod theme;
mod ui;

use app::{Host, Presence, State};
use client::{Client, DemoClient, Operation, Request};
use keys::{AppAction, Command, LeaderOutcome};
use prefs::Prefs;
use rune::{App, AppSpec, KeyEvent, PowerEvent, Tx, Waker};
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

fn init() -> State {
    let prefs = Prefs::load();
    if demo_requested() {
        let mut s = State::new(vec![hosts::demo()], prefs);
        s.connect_all();
        return s;
    }
    let (hosts, problems) = hosts::configured(&prefs);
    let mut s = if hosts.is_empty() { State::new(vec![hosts::demo()], prefs) } else { State::new(hosts, prefs) };
    s.prefs_path = Some(prefs::path());
    if !problems.is_empty() {
        s.notice = Some((problems.join(" · "), true));
    }
    s.connect_all();
    s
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
    s.jobs.set_waker(waker);
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let changed = s.tick(now);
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

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let now = s.now;
    // The leader works everywhere but in a text field, where Ctrl-A keeps its own meaning.
    if !tx.text_focused() || s.leader.active() {
        let bindings = s.bindings.clone();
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
            // The literal leader and tab numbers go to the terminal, which arrives with the
            // terminal slice.
            _ => return true,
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
    if tx.text_focused() {
        return false;
    }
    match ev.key {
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
        AppAction::ToggleInspector => s.toggle_inspector(),
        AppAction::SwitchBox => s.open_chooser(),
        AppAction::Help => s.commands_open = true,
        other => not_yet(s, other.title()),
    }
}

fn run_command(s: &mut State, command: Command, tx: &mut Tx) {
    let _ = tx;
    match command {
        Command::PreviousBox => s.select_relative(-1),
        Command::NextBox => s.select_relative(1),
        Command::Refresh => s.refresh(),
        Command::BoxChooser => s.open_chooser(),
        Command::Help => s.commands_open = true,
        Command::PreviousTerminal => s.cycle_terminal(-1),
        Command::NextTerminal => s.cycle_terminal(1),
        Command::Agent => {
            let agent = s.details.as_ref().and_then(|d| d.terminals().first().map(|e| e.id.clone()));
            if let Some(id) = agent {
                s.show_terminal(&id);
            }
        }
        Command::Focus => {
            s.toggle_sidebar();
            if s.prefs.sidebar_visible == s.prefs.inspector_open {
                s.toggle_inspector();
            }
        }
        Command::Disconnect => {
            if let Some(id) = s.active_host().map(|h| h.id.clone()) {
                s.disconnect(&id);
            }
        }
        other => not_yet(s, other.title()),
    }
}

fn on_focus(s: &mut State, focused: bool, _: &mut Tx) {
    s.set_presence(if focused { Presence::Focused } else { Presence::Visible });
}

fn on_visibility(s: &mut State, visible: bool, _: &mut Tx) {
    s.set_presence(if visible { Presence::Visible } else { Presence::Hidden });
}

fn on_power(s: &mut State, event: PowerEvent, _: &mut Tx) {
    if let PowerEvent::DidWake { .. } = event {
        s.retry_recovering();
    }
}

/// What the main window's demo would send Settings, for its scenes.
fn demo_snapshot() -> settings::Snapshot {
    let mut s = State::new(vec![hosts::demo()], Prefs::default());
    s.hosts.push(Host::new("lab", "Lab", "discobox://d1-lab", false, Arc::new(DemoClient::new(false))));
    s.prefs.saved_connections = vec![prefs::ConnectionProfile {
        name: "Lab".into(),
        endpoint: "discobox://d1-lab".into(),
        ..Default::default()
    }];
    s.connect_all();
    s.disconnect("lab");
    s.settings_snapshot()
}

/// Headless scenes run against the demo with jobs inline, so a snapshot shows data.
fn demo_scene(s: &mut State) {
    s.hosts = vec![hosts::demo()];
    s.prefs = Prefs::default();
    s.prefs_path = None;
    s.selected = None;
    s.jobs.set_inline(true);
    s.connect_all();
    for _ in 0..4 {
        s.tick(0.0);
    }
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

fn main() {
    init_logging();
    if std::env::args().any(|a| a == "--probe") {
        std::process::exit(probe());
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
            ("commands", |s| {
                demo_scene(s);
                s.commands_open = true;
            }),
            ("archived", |s| {
                demo_scene(s);
                s.filter = app::ActivityFilter::Archived;
            }),
            ("parents", |s| {
                demo_scene(s);
                s.prefs.box_grouping = prefs::Grouping::Parent;
            }),
            ("two-computers", |s| {
                demo_scene(s);
                s.hosts.push(Host::new("lab", "Lab", "discobox://lab", false, Arc::new(DemoClient::new(false))));
                s.jobs.set_inline(true);
                s.connect("lab");
                s.tick(0.0);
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
                s.hosts.push(Host::new("lab", "Lab", "discobox://lab", false, Arc::new(Down)));
                s.jobs.set_inline(true);
                s.connect("lab");
                s.tick(0.0);
                s.jobs.set_inline(false);
            }),
        ],
        ..AppSpec::new("Discobox", (1320.0, 850.0), init, ui::view)
    };
    rune::text::add_font(theme::JETBRAINS_MONO);
    let mut app = App::new(spec).on_focus(on_focus).on_visibility(on_visibility).on_power(on_power);
    let main_handle = app.handle();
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
                ("diagnostics", |w| w.tab = settings::Tab::Diagnostics),
                ("keybindings", |w| {
                    w.tab = settings::Tab::Keybindings;
                    w.shortcut_drafts[0].1 = rune::TextEdit::new("shift+q");
                }),
            ],
            ..AppSpec::new("Settings", (640.0, 680.0), settings::init, ui::settings::view)
        },
    );
    window.options.visible = false;
    let (settings_handle, _) = app.window(window);
    settings::install(main_handle, settings_handle);
    app.run();
}
