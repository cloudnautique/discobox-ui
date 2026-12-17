use super::*;
use crate::features::shell::{ManagerTab, PanelTab};
use crate::scenes::fixtures::connect_demo;
use crate::ui::parity;

/// The demo in the new shell: boxes listed, harnesses and approvals read.
pub(super) fn shell() -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    connect_demo(&mut s, 8);
    s
}

/// The demo with the Tasks page's boxes: two managers in the sidebar, demo-manager and
/// demo-web-manager, and tasks under each.
pub(super) fn tasks_shell() -> State {
    let mut s = State::new(vec![crate::hosts::demo_with_tasks()], Prefs::default());
    connect_demo(&mut s, 8);
    s
}

fn harness_step() -> State {
    let mut s = shell();
    s.open_onboarding(crate::features::onboarding::Step::Harness);
    s
}

/// The demo in the new shell with `id` open.
fn open_box(id: &str) -> State {
    let mut s = shell();
    s.select(BoxRef::new("demo", id));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s
}

fn rect_of(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no {key}"))
        .rect
}

/// The path of the agent terminal's region: the same node means the terminal wasn't remounted.
fn terminal_path(a11y: &str) -> String {
    let nodes: serde_json::Value = serde_json::from_str(a11y).unwrap();
    nodes
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["t"] == "Agent terminal")
        .map(|n| n["p"].as_str().unwrap().to_owned())
        .expect("an agent terminal")
}

/// Where the control `part` of the port keyed `prefix…` is (its key ends in `inspector::port_bind`).
fn find_port(rt: &Runtime<State>, prefix: &str, part: &str) -> Option<(f32, f32)> {
    let key = rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| e.key).find(|k| k.starts_with(prefix))?;
    rt.find(&format!("{key}{part}"))
}

/// Right edge of a node in the a11y tree, by the tail of its path.
fn right_edge(a11y: &str, key: &str) -> Option<f64> {
    let nodes: serde_json::Value = serde_json::from_str(a11y).unwrap();
    nodes.as_array().unwrap().iter().find(|n| n["p"].as_str().is_some_and(|p| p.ends_with(key))).map(|n| {
        let r = n["r"].as_array().unwrap();
        r[0].as_f64().unwrap() + r[2].as_f64().unwrap()
    })
}

/// Presses header B's Start, Stop, Restore or Repair, whose key is bound to its box and action.
fn press_primary(rt: &mut Runtime<State>) {
    let key = key_starting(rt, "box-primary~").expect("the primary action");
    press(rt, &key);
}

fn scene_of(s: &mut State) -> String {
    let taken = std::mem::replace(s, State::new(Vec::new(), Prefs::default()));
    let mut rt = Runtime::new(taken, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    let a11y = rt.a11y_json();
    *s = std::mem::replace(&mut rt.state, State::new(Vec::new(), Prefs::default()));
    a11y
}

fn ready(name: &str) -> crate::features::onboarding::Proposal {
    crate::features::onboarding::Proposal::parse(&format!(
        r#"{{"name":"{name}","repo":"acme/web","job":"Triage issues","ready":true}}"#
    ))
    .unwrap()
}

/// The onboarding step after the agent's request was answered and it wrote its proposal.
fn proposed_step() -> State {
    let mut s = checked_step();
    s.onboarding.set_api_unavailable(true); // the confirmation sheet's way
    s.start_onboarding();
    for t in 0..8 {
        s.tick(60.0 + f64::from(t) * 5.0);
    }
    let key = s.approvals.rows().find(|r| r.key.id == "demo-onboarding-read").expect("asked").key.clone();
    // Reviewed on the Needs you page, then back to the step it was asked from.
    let step = s.shell.page();
    s.review_approval_row(key);
    for t in 0..6 {
        s.tick(120.0 + f64::from(t) * 5.0);
    }
    s.answer_approval(false);
    s.close_approvals();
    s.shell.set_page(step);
    for t in 0..12 {
        s.tick(160.0 + f64::from(t) * 6.0);
    }
    s
}

/// Step 2 as the app left it with a Getting started box, for the restart and navigation tests.
fn on_step_two() -> State {
    let mut s = checked_step();
    s.onboarding.set_api_unavailable(true); // the confirmation sheet's way
    s.start_onboarding();
    for t in 0..8 {
        s.tick(60.0 + f64::from(t) * 5.0);
    }
    assert!(s.on_onboarding_agent());
    s
}

fn settle(s: &mut State, from: f64) {
    for t in 0..4 {
        s.tick(from + f64::from(t) * 3.0);
    }
}

/// The onboarding box, as the app had it before the test's own computer replaced the inventory.
fn agent_of(s: &State) -> crate::model::Sandbox {
    let agent = s.onboarding.agent().clone().unwrap();
    s.host(&agent.host).unwrap().find(&agent.id).unwrap().clone()
}

fn on_a_connected_computer(s: &mut State, fail_meta: bool) -> std::sync::Arc<Server> {
    let agent = s.onboarding.agent().clone().unwrap();
    let host = agent.host.clone();
    let project = s.host(&host).unwrap().project_id().map(str::to_owned).unwrap_or_default();
    let old = s.host(&host).unwrap().transport().clone();
    let mut one = crate::client::Request::new(crate::client::Operation::Sandbox).project(project).sandbox(&agent.id);
    one.sandbox_id = Some(agent.id.clone());
    let extra = old.perform(&one).ok().and_then(|b| serde_json::from_slice(&b).ok()).into_iter().collect();
    let server = std::sync::Arc::new(Server {
        extra,
        demo: crate::client::DemoClient::new(true),
        asked: Default::default(),
        fail_meta: fail_meta.into(),
        demo_ui_is: None,
        fail_once: Default::default(),
    });
    *s.hosts.iter_mut().find(|h| h.id() == host).unwrap().client_mut() = server.clone();
    server
}

/// Run *Create it* on a recorded computer and let every job land.
fn create_and_settle(s: &mut State) {
    // Each call ticks later than the last, so a second press is a later moment.
    static ROUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let base = 300.0 + 100.0 * f64::from(ROUND.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 1000);
    s.create_proposed_manager();
    for t in 0..10 {
        s.tick(base + f64::from(t) * 6.0);
    }
}

/// A connected computer's server, as recorded: it answers a create with the box and no `meta`
/// (the body carries none), and the app then names and tags it with the `meta` box action.
struct Server {
    demo: crate::client::DemoClient,
    asked: std::sync::Mutex<Vec<crate::client::Request>>,
    fail_meta: std::sync::atomic::AtomicBool,
    /// The runtime state and display state the inventory reports for `demo-ui`, when set.
    demo_ui_is: Option<(&'static str, &'static str)>,
    /// Operations that fail once, each with a plain server error.
    fail_once: std::sync::Mutex<Vec<crate::client::Operation>>,
    /// Boxes this computer lists besides the demo's (the onboarding box, which a real server
    /// would still list), as the server's JSON.
    extra: Vec<serde_json::Value>,
}

impl crate::client::Client for Server {
    fn perform(&self, r: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
        use std::sync::atomic::Ordering;
        self.asked.lock().unwrap().push(r.clone());
        {
            let mut failing = self.fail_once.lock().unwrap();
            if let Some(at) = failing.iter().position(|op| *op == r.operation) {
                failing.remove(at);
                return Err(crate::client::ClientError::new("HTTP 500: the pool is busy."));
            }
        }
        if r.action.as_deref() == Some("meta") && self.fail_meta.swap(false, Ordering::Relaxed) {
            return Err(crate::client::ClientError::new("HTTP 500: the pool is busy."));
        }
        let mut body = self.demo.perform(r)?;
        if let Some((state, display)) = self.demo_ui_is {
            let mut v: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let patch = |b: &mut serde_json::Value| {
                if b["id"] == "demo-ui" {
                    b["runtime"]["runtimeState"] = state.into();
                    b["runtime"]["displayState"] = display.into();
                }
            };
            match r.operation {
                crate::client::Operation::Sandboxes => {
                    v["sandboxes"].as_array_mut().unwrap().iter_mut().for_each(patch)
                }
                crate::client::Operation::Sandbox => patch(&mut v),
                _ => {}
            }
            body = serde_json::to_vec(&v).unwrap();
        }
        if r.operation == crate::client::Operation::Sandboxes && !self.extra.is_empty() {
            let mut v: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let list = v["sandboxes"].as_array_mut().unwrap();
            for b in &self.extra {
                if !list.iter().any(|x| x["id"] == b["id"]) {
                    list.push(b.clone());
                }
            }
            body = serde_json::to_vec(&v).unwrap();
        }
        if r.operation == crate::client::Operation::CreateBox {
            let mut b: serde_json::Value = serde_json::from_slice(&body).unwrap();
            b.as_object_mut().unwrap().remove("meta");
            return Ok(serde_json::to_vec(&b).unwrap());
        }
        Ok(body)
    }
}

/// The test's computer doesn't list the onboarding box, so a re-read drops it: put it back, as
/// a real server would still list it.
fn restore_agent(s: &mut State, b: &crate::model::Sandbox) {
    let agent = s.onboarding.agent().clone().unwrap();
    let h = s.hosts.iter_mut().find(|h| h.id() == agent.host).unwrap();
    if !h.boxes().iter().any(|x| x.id == b.id) {
        h.boxes_mut().push(b.clone());
    }
}

/// The harness step with the demo harness checked, ready to start.
fn checked_step() -> State {
    let mut s = harness_step();
    s.run_harness_check("demo", "demo-harness");
    for t in 0..30 {
        s.tick(10.0 + f64::from(t));
    }
    assert_eq!(
        s.harness_check("demo", "demo-harness").map(|c| c.outcome()),
        Some(crate::features::harness::Outcome::Passed)
    );
    s
}

fn manager_count(s: &State) -> usize {
    s.hosts.iter().flat_map(|h| h.boxes().iter()).filter(|b| b.tag("manager").is_some()).count()
}

/// Home with managers and a harness set up.
fn home_ready() -> State {
    let mut s = shell();
    s.open_home();
    s
}

fn harnesses_page() -> State {
    let mut s = shell();
    s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
    s
}

fn inline_state() -> State {
    let mut s = shell();
    s.jobs.set_inline(true);
    for t in 0..6 {
        s.tick(f64::from(t));
    }
    s
}

mod agents;
mod approvals;
mod approvals_bound;
mod bulk;
mod editor;
mod harnesses_tests;
mod header;
mod header_guard_tests;
mod home_fixtures;
mod home_layout;
mod home_load;
mod home_rules;
mod home_tests;
mod managers_tests;
mod names;
mod onboarding_computers;
mod onboarding_confirm;
mod onboarding_create;
mod onboarding_resume;
mod onboarding_tests;
mod panel_services_tests;
mod panel_tests;
mod purge;
mod rail;
mod recognise;
mod review;
mod review_checklist;
mod review_credentials;
mod review_github_setup;
mod review_safety;
mod sidebar;
mod sidebar_build;
mod sidebar_resize;
mod signin_tests;
mod statusbar;
mod task_rail;
mod terminal;
mod usage_card;
mod words;
mod work_inbox;
mod workers;
