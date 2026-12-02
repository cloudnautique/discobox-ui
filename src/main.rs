//! Discobox: the native client for Discobox boxes, on Rune.

mod app;
mod client;
mod jobs;
mod model;
mod keys;
mod net;
mod prefs;
mod theme;
mod ui;

use app::{Computer, State};
use client::{ApiClient, BridgeRequest, Client, DemoClient, Operation, SharedClient};
use rune::{App, AppSpec, KeyEvent, Tx, Waker};
use std::sync::Arc;

fn demo_requested() -> bool {
    std::env::args().any(|a| a == "--demo") || std::env::var_os("DISCOBOX_DEMO").is_some()
}

/// `--name value` or `--name=value`.
fn flag(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let long = format!("--{name}");
    args.iter().enumerate().find_map(|(i, a)| {
        if a == &long {
            args.get(i + 1).cloned()
        } else {
            a.strip_prefix(&format!("{long}=")).map(str::to_string)
        }
    })
}

/// The server to open on, and how to show it in the sidebar.
fn server() -> Result<(net::endpoint::Endpoint, Computer), String> {
    let (endpoint, name) = net::config::choose_server(flag("server").as_deref())?;
    let local = endpoint.is_local();
    let label = match (&name, &endpoint) {
        (Some(n), _) => n.clone(),
        (None, e) if e.is_local() => "This Computer".to_string(),
        (None, net::endpoint::Endpoint::Http(u)) => u.split("://").nth(1).unwrap_or(u).to_string(),
        (None, net::endpoint::Endpoint::Iroh { peer, .. }) => peer.short(),
        (None, e) => e.address(),
    };
    Ok((endpoint.clone(), Computer { id: endpoint.key(), name: label, local }))
}

fn init() -> State {
    if demo_requested() {
        let mut s = State::new(Arc::new(DemoClient::new(false)), Computer { id: "local".into(), name: "This Computer".into(), local: true });
        s.connect();
        return s;
    }
    let mut s = match server() {
        Ok((endpoint, computer)) => State::new(Arc::new(ApiClient::new(endpoint, Default::default())), computer),
        Err(e) => {
            let mut s = State::new(Arc::new(DemoClient::new(false)), Computer { id: "error".into(), name: "No server".into(), local: true });
            s.notice = Some((format!("Couldn’t choose a server: {e}"), true));
            s
        }
    };
    s.connect();
    s
}

/// `discobox --probe [--server ADDRESS]`: connect as the window would and print what answers.
fn probe() -> i32 {
    let (endpoint, computer) = match server() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("choose a server: {e}");
            return 2;
        }
    };
    println!("server   {} ({})", endpoint.address(), computer.name);
    let client = ApiClient::new(endpoint, Default::default());
    let project = match client.perform(&BridgeRequest::new(Operation::DefaultProject)) {
        Ok(body) => serde_json::from_slice::<serde_json::Value>(&body).ok()
            .and_then(|v| v.get("id").and_then(|i| i.as_str()).map(str::to_string))
            .unwrap_or_else(|| "default".into()),
        Err(e) if e.kind == client::ErrorKind::Unauthorized => {
            println!("project  record refused ({}); using default", e.message);
            "default".into()
        }
        Err(e) => {
            eprintln!("project  {e} [{:?}]", e.kind);
            return 1;
        }
    };
    println!("project  {project}");
    match client.perform(&BridgeRequest::new(Operation::Sandboxes).project(&project))
        .and_then(|b| client::decode::<model::SandboxList>(Operation::Sandboxes, &b))
    {
        Ok(list) => {
            println!("boxes    {}", list.sandboxes.len());
            for b in &list.sandboxes {
                println!("  {:<22} {:<10} {:<40} {}", b.id, b.lifecycle().title(), b.repository().unwrap_or_default(), b.title());
            }
            0
        }
        Err(e) => {
            eprintln!("boxes    {e} [{:?}]", e.kind);
            1
        }
    }
}

fn setup(s: &mut State, waker: Waker) {
    s.jobs.set_waker(waker);
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let changed = s.tick(now);
    if let Some(at) = s.next_wake() {
        tx.wake_at(at);
    }
    changed
}

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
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

/// Headless scenes run against the demo with jobs inline, so a snapshot shows data.
fn demo_scene(s: &mut State) {
    s.client = Arc::new(DemoClient::new(false));
    s.jobs.set_inline(true);
    s.connect();
    s.tick(0.0);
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
                s.appearance = theme::Appearance::Dark;
            }),
            ("light", |s| {
                demo_scene(s);
                s.appearance = theme::Appearance::Light;
            }),
            ("archived", |s| {
                demo_scene(s);
                s.filter = app::ActivityFilter::Archived;
            }),
            ("parents", |s| {
                demo_scene(s);
                s.grouping = app::Grouping::Parent;
            }),
        ],
        ..AppSpec::new("Discobox", (1320.0, 850.0), init, ui::view)
    };
    rune::text::add_font(theme::JETBRAINS_MONO);
    App::new(spec).run();
}
