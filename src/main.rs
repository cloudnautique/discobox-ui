//! Discobox: the native client for Discobox boxes, on Rune.

mod app;
mod client;
mod jobs;
mod model;
mod theme;
mod ui;

use app::{Computer, State};
use client::{CompanionClient, DemoClient, SharedClient};
use rune::{App, AppSpec, KeyEvent, Tx, Waker};
use std::sync::Arc;

fn demo_requested() -> bool {
    std::env::args().any(|a| a == "--demo") || std::env::var_os("DISCOBOX_DEMO").is_some()
}

fn init() -> State {
    let computer_name = "This Computer".to_string();
    let client: SharedClient = if demo_requested() {
        Arc::new(DemoClient::new(false))
    } else {
        Arc::new(CompanionClient::new(CompanionClient::locate(), CompanionClient::local_endpoint()))
    };
    let mut s = State::new(client, Computer { id: "local".into(), name: computer_name, local: true });
    s.connect();
    s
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

fn main() {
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
