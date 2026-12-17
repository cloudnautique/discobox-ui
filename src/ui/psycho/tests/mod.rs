use super::activity::ActivityAction;
use super::boxes::BoxesAction;
use super::commands::CommandsAction;
use super::harness::HarnessWindowAction;
use super::inspector::ServicesAction;
use super::new_box::NewBoxAction;
use super::pool::PoolAction;
use super::settings::{CatalogAction, ConnectionsAction, KeybindingsAction, PageAction};
use super::shell::ShellAction;
use super::statusbar::StatusBarAction;
use super::workspace::WorkspaceAction;
use super::*;
use crate::app::{BoxRef, State};
use crate::features::github::settings::IdentityAction;
use crate::prefs::Prefs;
use crate::scenes::fixtures::connect_demo;
use rune::{Env, Runtime};

thread_local! {
    /// How many models this thread has turned into JSON for a script (`PsychoUi::render`).
    pub(super) static SERIALISED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The demo with `box_id` selected and its services read.
fn demo(box_id: &str) -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    connect_demo(&mut s, 4);
    s.select(BoxRef::new("demo", box_id));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s
}

/// The demo's answers from a client that says it isn't the demo, so Open buttons are enabled
/// (`canOpen`). Forwards were already bound by the demo (no listeners), and every request still
/// goes to the in-process fixture, never a server.
struct LabClient(crate::client::DemoClient);

impl crate::client::Client for LabClient {
    fn perform(&self, request: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
        self.0.perform(request)
    }
}

fn lab(box_id: &str) -> State {
    let mut s = demo(box_id);
    *s.hosts[0].client_mut() = std::sync::Arc::new(LabClient(crate::client::DemoClient::new(true)));
    assert!(!s.is_demo() && s.services.workspace().is_available());
    s
}

/// Presses a probe the script draws in place of the panel (open at Services), which dispatches `action` (JSON),
/// and returns the runtime after the press.
fn press_probe_runtime(s: State, action: &str) -> Runtime<State> {
    press_probe_view(s, "panel", action)
}

/// [`press_probe_runtime`] with the probe standing in for the view `view`.
fn press_probe_view(s: State, view: &str, action: &str) -> Runtime<State> {
    let source = format!(
        "import {{ dispatch }} from \"@app\";\n\
         export function {view}() {{ return <col><box key=\"probe\" w={{40}} h={{40}} onPress={{() => dispatch({action})}} /></col>; }}"
    );
    s.psycho.script.reload(embedded().with("init.tsx", source.as_str())).unwrap();
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let Some((x, y)) = rt.find("probe") else {
        panic!("no probe: {:?}", rt.state.psycho.script.error());
    };
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    rt
}

/// [`press_probe_runtime`], returning the links the app asked to open.
fn press_probe(s: State, action: &str) -> Vec<String> {
    press_probe_runtime(s, action).take_url_requests()
}

fn json(text: &str) -> Data {
    Data::from_json(&serde_json::from_str(text).unwrap())
}

// Scenes: the window's accessibility tree for a state, as names and roles, with no GPU. The
// pixel parity these scenes gated (`ui::parity`) passed before the Rust views were removed; what
// stays checked is what the views say and offer, so a restyle needs no test change.

/// Draws `s` and returns the whole window's accessibility tree, failing on a script error.
fn scene(s: State) -> String {
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    if let Some(error) = rt.state.psycho.script.error() {
        panic!("script error: {error}");
    }
    rt.a11y_json()
}

#[track_caller]
fn says(a11y: &str, wanted: &[&str]) {
    for w in wanted {
        assert!(a11y.contains(w), "{w:?} missing from {a11y}");
    }
}

#[track_caller]
fn never_says(a11y: &str, unwanted: &[&str]) {
    for w in unwanted {
        assert!(!a11y.contains(w), "{w:?} shouldn’t show in {a11y}");
    }
}

fn press(rt: &mut Runtime<State>, key: &str) {
    rt.frame(rt.state.now + 0.01);
    let Some((x, y)) = rt.find(key) else { panic!("no {key}: {:?}", rt.state.psycho.script.error()) };
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(rt.state.now + 0.02);
}

/// The key of the one element whose key starts with `prefix` (confirm controls carry a suffix
/// bound to what they were drawn for, `ui::bound::suffix`).
fn key_starting(rt: &Runtime<State>, prefix: &str) -> Option<String> {
    let mut found: Vec<String> =
        rt.elements().into_iter().filter_map(|e| e.key).filter(|k| k.starts_with(prefix)).collect();
    found.dedup();
    assert!(found.len() <= 1, "more than one key starts with {prefix}: {found:?}");
    found.pop()
}

fn runtime(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

fn json_action(text: &str) -> Action {
    Action::decode(&json(text)).unwrap()
}

/// The accessibility item whose text starts with `label`.
fn item(a11y: &str, label: &str) -> serde_json::Value {
    let items: Vec<serde_json::Value> = serde_json::from_str(a11y).unwrap();
    items
        .into_iter()
        .find(|i| i["t"].as_str().is_some_and(|t| t.starts_with(label)))
        .unwrap_or_else(|| panic!("no {label:?} in {a11y}"))
}

fn secret(s: &mut State, environment: &str, host: &str, token: &str) {
    let d = draft(s);
    d.show_secrets = true;
    d.add_secret();
    let item = d.secrets.last_mut().unwrap();
    item.environment = rune::TextEdit::new(environment);
    item.host = rune::TextEdit::new(host);
    item.token = rune::TextEdit::new(token);
}

fn draft(s: &mut State) -> &mut crate::features::new_box::NewBox {
    s.new_box.as_mut().unwrap()
}

type NewBoxScene = (&'static str, Box<dyn Fn() -> State>);

/// The demo's pool, with `resources` as the pool reported them.
fn with_pool(resources: serde_json::Value) -> impl Fn() -> State {
    move || {
        let mut s = new_box();
        draft(&mut s).catalog.pools[0].resources = resources.clone();
        s
    }
}

fn reported(disk_free_gib: f64, memory_free_gib: f64, cpu: f64, age_seconds: f64) -> serde_json::Value {
    let gib = crate::resources::GIB;
    let at = chrono::DateTime::<chrono::Utc>::from(
        std::time::SystemTime::now() - std::time::Duration::from_secs_f64(age_seconds),
    );
    serde_json::json!({"reportedAt": at.to_rfc3339(),
        "memory": {"availableBytes": memory_free_gib * gib, "capacityBytes": 16.0 * gib},
        "total": {"cpuVcpus": cpu, "capacityVcpus": 8},
        "storage": {"filesystem": {"totalBytes": 100.0 * gib, "freeBytes": disk_free_gib * gib}}})
}

// The New box sheet (`psycho/newbox/view.tsx`).

/// The demo with the New box sheet open and its catalog loaded.
fn new_box() -> State {
    let mut s = demo("demo-ui");
    s.open_new_box();
    s.tick(0.0);
    s
}

// The Pool resources sheet (`psycho/pool/sheet.tsx`).

/// The demo with the Pool resources sheet open; `start` wakes the stopped demo box first.
fn pool_sheet(start: bool) -> State {
    let mut s = demo("demo-ui");
    if start {
        s.box_action(&BoxRef::new("demo", "demo-api"), "start", None);
        s.tick(0.0);
        s.notice = None;
    }
    s.open_pool_resources("demo");
    s.tick(0.0);
    s
}

mod act6;
mod asks;
mod chat;
mod commands_sheet;
mod engine;
mod new_box_scenes;
use new_box_scenes::new_box_scenes;
mod new_box_tests;
mod new_shell;
mod pool_list;
mod pool_sheet;
mod render_memo;
mod scoped_controls;
mod settings_window;
mod taskboard;
