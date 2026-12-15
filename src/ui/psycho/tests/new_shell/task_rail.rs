use super::*;
use crate::features::task_rail::TaskTab;

// The task rail (`src/ui/task_rail.rs`, `psycho/work/rail.tsx`) and the header's buttons for it.

/// The demo's lead `demo-ui` opened from Work, after `edit` changed the inventory.
fn rail_with(edit: impl FnOnce(&mut Vec<crate::model::Sandbox>)) -> State {
    let mut s = shell();
    edit(s.edit_host_inventory("demo").expect("the demo").boxes_mut());
    s.open_lead(BoxRef::new("demo", "demo-ui"));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s
}

fn rail() -> State {
    rail_with(|_| {})
}

fn sandbox(json: serde_json::Value) -> crate::model::Sandbox {
    serde_json::from_value(json).expect("a sandbox")
}

/// A task box under `demo-ui`.
fn task(id: &str, name: &str, tags: serde_json::Value, runtime: serde_json::Value) -> crate::model::Sandbox {
    sandbox(serde_json::json!({
        "id": id, "projectId": "demo", "parentSandboxId": "demo-ui", "displayName": name,
        "runtime": runtime, "meta": {"tags": tags}, "poolId": "local",
    }))
}

fn running(message: Option<&str>) -> serde_json::Value {
    let program =
        message.map_or(serde_json::json!({"state": "idle"}), |m| serde_json::json!({"state": "working", "msg": m}));
    serde_json::json!({
        "state": "ready", "runtimeState": "running",
        "agentStatus": {"sessions": [{"primary": true, "execStatus": "running", "programStatus": program}]},
    })
}

/// Tasks with every kind of light, and links of every kind.
fn busy_rail() -> State {
    rail_with(|boxes| {
        let repo = serde_json::json!({"repo": "acme/discobox", "issue": "12", "pr": "18", "job": "implement"});
        boxes.push(task("task-working", "Implement pagination", repo, running(Some("Writing the cursor tests"))));
        boxes.push(task(
            "task-idle",
            "Update the docs",
            serde_json::json!({"repo": "acme/discobox", "pr": "21"}),
            running(None),
        ));
        boxes.push(task(
            "task-failed",
            "Bump the toolchain",
            serde_json::json!({"repo": "../escape", "pr": "10"}),
            serde_json::json!({"state": "failed", "errorMessage": "Source delivery needs attention."}),
        ));
    })
}

/// The lead's own issue, with no task boxes.
fn rail_without_tasks() -> State {
    rail_with(|boxes| {
        boxes.retain(|b| b.id != "demo-api");
        let lead = boxes.iter_mut().find(|b| b.id == "demo-ui").expect("the lead");
        let tags = lead.meta.get_or_insert_default().tags.get_or_insert_default();
        tags.insert("repo".into(), "acme/discobox".into());
        tags.insert("issue".into(), "7".into());
    })
}

fn tasks_json(op: &str) -> Action {
    json_action(&format!(r#"{{"type":"tasks","action":{op}}}"#))
}

/// The list is on screen.
fn listed(rt: &Runtime<State>) -> bool {
    rt.a11y_json().contains("Tasks · ")
}

fn opened(s: &State) -> Option<BoxRef> {
    s.task_rail.pane().map(|p| p.target().clone())
}

fn list(s: &State) -> tasks::TaskListModel {
    tasks::model(s, &s.selected_family().expect("the lead's family"), false)
}

#[test]
fn scene_task_rail() {
    let a11y = scene(rail());
    says(&a11y, &["Tasks · 1", "Native macOS workspace", "Review API pagination", "Issue #12", "acme/discobox #12"]);
    says(&a11y, &["Maximize agent", "Hide tasks"]);
    never_says(&a11y, &["No child boxes reported."]);
    assert!(a11y.contains("work.task.demo-api"), "the task card is keyed by its box");
    assert_eq!(list(&rail()).work.iter().flat_map(|w| &w.tasks).next().unwrap().note, "review · Stopped");
}

#[test]
fn scene_task_rail_states() {
    let s = busy_rail();
    let m = list(&s);
    let cards: Vec<_> = m.work.iter().flat_map(|w| &w.tasks).collect();
    let working = cards.iter().find(|c| c.key.id == "task-working").expect("the working task");
    assert!(working.note.starts_with("implement · "), "{}", working.note);
    assert_eq!(working.activity.as_deref(), Some("Writing the cursor tests"));
    assert!(working.working);
    let failed = cards.iter().find(|c| c.key.id == "task-failed").expect("the failed task");
    assert_eq!(failed.light, boxes::Light::Error);
    // A repository that isn't owner/name has a title and no links.
    let escape = m.work.iter().find(|w| w.title.as_deref() == Some("../escape PR #10")).expect("the unsafe repository");
    assert!(escape.links.is_empty());
    let a11y = scene(s);
    says(&a11y, &["Tasks · 4", "Issue #12", "PR #18", "PR #21", "acme/discobox PR #21", "../escape PR #10"]);
    says(&a11y, &["Bump the toolchain", "Update the docs", "Implement pagination"]);
    says(&scene(rail_without_tasks()), &["Tasks · 0", "Issue #7", "No child boxes reported."]);
    // A box with nothing to list has no rail, and nothing in the header for one.
    let mut s = rail();
    s.edit_host_inventory("demo").unwrap().boxes_mut().retain(|b| b.id != "demo-api");
    s.tick(0.0);
    never_says(&scene(s), &["Tasks · ", "Show tasks", "Hide tasks"]);
}

#[test]
fn the_header_shows_and_hides_the_rail_and_the_agent_maximizes_and_comes_back() {
    let mut rt = runtime(open_box("demo-ui"));
    assert!(!listed(&rt), "a box opens without its rail");
    says(&rt.a11y_json(), &["Show tasks"]);
    press(&mut rt, "box-tasks");
    assert!(listed(&rt));
    press(&mut rt, "box-tasks");
    assert!(!listed(&rt));

    press(&mut rt, "box-tasks");
    press(&mut rt, "tasks-maximize");
    assert!(rt.state.in_focus_mode());
    assert!(!listed(&rt) && rt.find("nav-home").is_none());
    press(&mut rt, "box-restore-layout");
    assert!(!rt.state.in_focus_mode() && listed(&rt));
    assert!(rt.find("box-restore-layout").is_none());

    press(&mut rt, "tasks-close");
    assert!(!listed(&rt));
}

/// Leader `z`, as typed.
fn maximize_chord(rt: &mut Runtime<State>) {
    rt.on_key = Some(crate::on_key);
    rt.key(rune::KeyEvent { key: rune::Key::Text("a".into()), mods: rune::Mods { ctrl: true, ..Default::default() } });
    rt.frame(rt.state.now + 0.02);
    rt.key(rune::KeyEvent { key: rune::Key::Text("z".into()), mods: rune::Mods::default() });
    rt.frame(rt.state.now + 0.02);
}

#[test]
fn maximizing_from_a_page_shows_the_agent_and_restoring_goes_back_to_the_page() {
    // A worker opens on its Activity page.
    let mut rt = runtime(open_box("demo-worker-triage"));
    assert!(rt.state.worker_page());
    maximize_chord(&mut rt);
    assert!(rt.state.in_focus_mode() && !rt.state.worker_page());
    assert!(rt.find("pane-agent").is_some() && rt.find("nav-home").is_none(), "its agent fills the window");
    press(&mut rt, "box-restore-layout");
    assert!(!rt.state.in_focus_mode() && rt.state.worker_page());

    for tab in [ManagerTab::Overview, ManagerTab::Reports, ManagerTab::Jobs] {
        let mut s = open_box("demo-manager");
        s.set_manager_tab(tab);
        let mut rt = runtime(s);
        maximize_chord(&mut rt);
        assert_eq!((rt.state.in_focus_mode(), rt.state.manager_tab()), (true, ManagerTab::Terminal));
        assert!(rt.find("pane-agent").is_some(), "{tab:?}");
        press(&mut rt, "box-restore-layout");
        assert_eq!((rt.state.in_focus_mode(), rt.state.manager_tab()), (false, tab));
    }

    // No box, no agent: the sidebar stays.
    for open in [State::open_home as fn(&mut State), State::open_work] {
        let mut s = shell();
        open(&mut s);
        let mut rt = runtime(s);
        maximize_chord(&mut rt);
        assert!(!rt.state.in_focus_mode() && rt.find("nav-home").is_some());
    }
}

/// The panel's Usage link leaves a maximized box for a page with no box header: the way back is
/// still on screen.
#[test]
fn a_page_reached_while_maximized_offers_the_layout_back() {
    let mut rt = runtime(rail());
    assert!(rt.find("page-restore-layout").is_none());
    press(&mut rt, "tasks-maximize");
    press(&mut rt, "pill-usage");
    // Below the panel's fold, as someone tabbing to it presses it.
    assert!(rt.accessibility_action("panel-usage", rune::accesskit::Action::Click, None));
    rt.frame(rt.state.now + 0.02);
    assert!(rt.state.in_focus_mode() && rt.find("nav-home").is_none());
    assert!(rt.find("box-restore-layout").is_none(), "Harnesses has no box header");
    says(&rt.a11y_json(), &["Restore agent layout"]);
    press(&mut rt, "page-restore-layout");
    assert!(!rt.state.in_focus_mode() && rt.find("nav-home").is_some());
    assert!(rt.find("page-restore-layout").is_none());
}

/// The floating panel covers the lead's terminal, never the rail: a task's header stays in reach.
#[test]
fn the_floating_panel_leaves_the_rail_uncovered_beside_and_under_the_terminal() {
    for (size, beside) in [((1320.0, 850.0), true), ((1000.0, 650.0), false)] {
        let mut s = rail();
        // A wide sidebar leaves less than the two need side by side.
        s.prefs.shell_sidebar_width = (!beside).then_some(300.0);
        let mut rt = Runtime::new(s, crate::ui::view, size, Env::new(true, 1.0));
        rt.frame(0.0);
        press(&mut rt, "work.task.demo-api");
        press(&mut rt, "pill-toggle");
        for at in [1.0, 1.3, 1.6] {
            rt.invalidate();
            rt.frame(at);
        }
        let (lead, rail, panel) =
            (rect_of(&rt, "panel-work"), rect_of(&rt, "task-rail"), rect_of(&rt, "panel-floating"));
        if beside {
            assert!(rail[0] >= lead[0] + lead[2], "beside: {lead:?} {rail:?}");
            assert!(panel[0] + panel[2] <= rail[0], "{panel:?} over {rail:?}");
        } else {
            assert!(rail[1] >= lead[1] + lead[3], "under: {lead:?} {rail:?}");
            assert!(panel[1] + panel[3] <= rail[1], "{panel:?} over {rail:?}");
        }
        // And the task's own controls work with the panel open.
        press(&mut rt, "task-view-Services");
        assert_eq!(rt.state.task_rail.pane().unwrap().tab(), TaskTab::Services);
        assert!(rt.state.panel_showing());
        press(&mut rt, "task-back");
        assert!(opened(&rt.state).is_none());
    }
}

#[test]
fn a_task_card_opens_its_terminal_tabs_and_back() {
    let mut rt = runtime(rail());
    press(&mut rt, "work.task.demo-api");
    assert_eq!(opened(&rt.state), Some(BoxRef::new("demo", "demo-api")));
    rt.state.tick(0.1);
    rt.invalidate();
    rt.frame(0.1);
    let a11y = rt.a11y_json();
    says(&a11y, &["Review API pagination", "Start Box", "Reload task", "Saved terminal state · Read only"]);
    for (key, tab) in [("Files", TaskTab::Files), ("Changes", TaskTab::Changes), ("Services", TaskTab::Services)] {
        press(&mut rt, &format!("task-view-{key}"));
        assert_eq!(rt.state.task_rail.pane().unwrap().tab(), tab);
    }
    press(&mut rt, "task-back");
    assert!(opened(&rt.state).is_none() && rt.find("work.task.demo-api").is_some());
}

#[test]
fn escape_outside_the_terminal_steps_out_of_the_rail() {
    let mut rt = runtime(rail());
    rt.on_key = Some(crate::on_key);
    press(&mut rt, "work.task.demo-api");
    let escape = |rt: &mut Runtime<State>| {
        rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
        rt.frame(rt.state.now + 0.02);
    };
    // The card is gone: the keyboard is in the rail, not in the lead's terminal, where Esc would
    // interrupt its agent.
    let focused = |rt: &Runtime<State>| rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
    assert_eq!(focused(&rt).as_deref(), Some("task-back"));
    escape(&mut rt);
    assert_eq!((opened(&rt.state), rt.state.task_rail_visible()), (None, true));
    assert_eq!(focused(&rt).as_deref(), Some("work.task.demo-api"), "the keyboard stays in the rail");
    escape(&mut rt);
    assert!(!rt.state.task_rail_visible());

    // The *Tasks* button leaves it there too.
    press(&mut rt, "box-tasks");
    press(&mut rt, "work.task.demo-api");
    press(&mut rt, "task-back");
    assert_eq!(focused(&rt).as_deref(), Some("work.task.demo-api"));
}

/// P3: the button is another button once it would start another task.
#[test]
fn start_is_keyed_by_the_task_it_starts() {
    let mut s = busy_rail();
    let stopped = task(
        "task-stopped",
        "Tidy up",
        serde_json::json!({}),
        serde_json::json!({"state": "ready", "displayState": "stopped"}),
    );
    s.edit_host_inventory("demo").unwrap().boxes_mut().push(stopped);
    s.tick(0.0);
    let mut rt = runtime(s);
    let mut key_of = |id: &str| {
        rt.state.open_task(BoxRef::new("demo", id));
        rt.invalidate();
        rt.frame(rt.state.now + 0.3);
        rt.frame(rt.state.now + 0.6);
        key_starting(&rt, "start-task~").expect("Start Box")
    };
    let (first, second) = (key_of("demo-api"), key_of("task-stopped"));
    assert_ne!(first, second);
    // A press that began on one task's button ends on nothing once another is open.
    rt.state.open_task(BoxRef::new("demo", "demo-api"));
    rt.invalidate();
    rt.frame(rt.state.now + 0.9);
    let (x, y) = rt.find(&first).unwrap();
    rt.pointer_down(x, y);
    rt.state.open_task(BoxRef::new("demo", "task-stopped"));
    rt.invalidate();
    rt.frame(rt.state.now + 1.2);
    rt.pointer_up(x, y);
    for id in ["demo-api", "task-stopped"] {
        let target = BoxRef::new("demo", id);
        assert!(!rt.state.is_pending(&target) && !rt.state.find_box(&target).unwrap().has_running_runtime(), "{id}");
    }
}

#[test]
fn task_actions_recheck_what_the_rail_shows() {
    // Only a task of the lead's family opens: not another box, nor the lead itself.
    let mut s = rail();
    for id in ["demo-tests", "demo-ui", "gone"] {
        apply(&mut s, tasks_json(&format!(r#"{{"op":"open","key":{{"host":"demo","box":"{id}"}}}}"#)), None);
        assert!(opened(&s).is_none(), "{id}");
    }
    // Without the rail showing, nothing runs.
    apply(&mut s, tasks_json(r#"{"op":"close"}"#), None);
    apply(&mut s, tasks_json(r#"{"op":"open","key":{"host":"demo","box":"demo-api"}}"#), None);
    assert!(opened(&s).is_none());
    // A services press from a tab that is no longer on screen is refused.
    let stale = json_action(r#"{"type":"taskServices","pane":"1","action":{"type":"refreshServices"}}"#);
    apply(&mut s, stale, None);
}

#[test]
fn task_links_open_only_the_works_own_pages() {
    let open = |s: State, url: &str| {
        let action = format!(r#"{{ type: "tasks", action: {{ op: "link", url: "{url}" }} }}"#);
        press_probe_view(s, "taskList", &action).take_url_requests()
    };
    let issue = "https://github.com/acme/discobox/issues/12";
    assert_eq!(open(rail(), issue), [issue]);
    let pr = "https://github.com/acme/discobox/pull/18";
    assert_eq!(open(busy_rail(), pr), [pr]);
    for other in ["https://example.com/", "https://github.com/acme/discobox/issues/13", "file:///etc/passwd"] {
        assert!(open(rail(), other).is_empty(), "{other} isn't one of the work's links");
    }
}
