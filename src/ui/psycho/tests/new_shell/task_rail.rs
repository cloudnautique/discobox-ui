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
    never_says(&a11y, &["No child tasks reported."]);
    assert!(a11y.contains("work.task.demo-api"), "the task card is keyed by its task");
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
    says(&scene(rail_without_tasks()), &["Tasks · 0", "Issue #7", "No child tasks reported."]);
    // A box with nothing to list has no rail, and nothing in the header for one.
    let mut s = rail();
    s.edit_host_inventory("demo").unwrap().boxes_mut().retain(|b| b.id != "demo-api");
    s.tick(0.0);
    never_says(&scene(s), &["Tasks · ", "Show tasks", "Hide tasks"]);
}

#[test]
fn the_header_shows_and_hides_the_rail_and_the_agent_maximizes_and_comes_back() {
    let mut rt = runtime(open_box("demo-ui"));
    assert!(!listed(&rt), "a task opens without its rail");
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

    // A manager's agent fills the window from its chat or its reports, and they come back.
    for tab in [ManagerTab::Chat, ManagerTab::Reports] {
        let mut s = open_box("demo-manager");
        s.set_manager_tab(tab);
        let mut rt = runtime(s);
        maximize_chord(&mut rt);
        assert!(rt.state.in_focus_mode());
        assert!(rt.find("pane-agent").is_some() && rt.find("chat-page").is_none(), "{tab:?}");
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
    assert!(rt.accessibility_action("panel-usage", rune::a11y::Action::Click, None));
    rt.frame(rt.state.now + 0.02);
    assert!(rt.state.in_focus_mode() && rt.find("nav-home").is_none());
    assert!(rt.find("box-restore-layout").is_none(), "Harnesses has no task header");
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

/// What is drawn, not only what the state says: the shells go from the window and come back.
#[test]
fn maximizing_takes_the_shells_off_the_screen() {
    let mut s = open_box("demo-ui");
    s.toggle_shells();
    settle(&mut s, 1.0);
    let mut rt = runtime(s);
    assert!(rt.find("shell-companion").is_some());
    maximize_chord(&mut rt);
    assert!(rt.find("shell-companion").is_none() && rt.find("pane-agent").is_some());
    press(&mut rt, "box-restore-layout");
    assert!(rt.find("shell-companion").is_some());
}

/// The header offers the rail on a worker's Activity page too; asking for it there shows the
/// worker's terminal, which the rail goes beside.
#[test]
fn show_tasks_on_a_workers_activity_page_goes_to_its_terminal() {
    let mut rt = runtime(open_box("demo-worker-triage"));
    assert!(rt.state.worker_page());
    press(&mut rt, "box-tasks");
    assert!(!rt.state.worker_page() && rt.state.task_rail_visible());
    assert!(listed(&rt) && rt.find("pane-agent").is_some());
}

/// Beside the terminal from 760 wide, under it below that. The services rail's column doesn't count.
#[test]
fn the_rail_goes_under_the_terminal_when_the_content_is_narrow() {
    for (content, beside) in [(770.0, true), (750.0, false)] {
        let mut s = rail();
        s.prefs.shell_sidebar_width = Some(250.0);
        assert!(s.services_rail_showing());
        let window = 250.0 + content + crate::ui::psycho::rail::WIDTH + 1.0;
        let mut rt = Runtime::new(s, crate::ui::view, (window, 700.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.3);
        let (lead, rail) = (rect_of(&rt, "panel-work"), rect_of(&rt, "task-rail"));
        assert_eq!(rail[0] >= lead[0] + lead[2], beside, "{content}: {lead:?} {rail:?}");
        assert_eq!(rail[1] >= lead[1] + lead[3], !beside, "{content}: {lead:?} {rail:?}");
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
    says(&a11y, &["Review API pagination", "Start Task", "Reload task", "Saved terminal state · Read only"]);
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
        key_starting(&rt, "start-task~").expect("Start Task")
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

/// P3: *Review approvals* is another button once it would review another task, or once the number
/// it shows changes.
#[test]
fn review_approvals_is_keyed_by_the_task_and_the_count_it_shows() {
    // `demo-ui` has requests of its own: here it is a task beside `demo-api`, which has one.
    let client = crate::client::DemoClient::new(true);
    client.set_worker_approval_pending(true);
    let mut s = shell();
    *s.hosts[0].client_mut() = std::sync::Arc::new(client);
    s.refresh_approvals();
    for b in s.edit_host_inventory("demo").unwrap().boxes_mut().iter_mut() {
        if b.id == "demo-ui" || b.id == "demo-api" {
            b.parent_sandbox_id = Some("demo-tests".into());
        }
    }
    s.open_lead(BoxRef::new("demo", "demo-tests"));
    for _ in 0..4 {
        s.tick(0.0);
    }
    let (one, other) = (BoxRef::new("demo", "demo-api"), BoxRef::new("demo", "demo-ui"));
    for task in [&one, &other] {
        assert!(s.approvals.count_for_box(&task.host, &task.id) > 0, "{task:?} has requests");
    }

    let mut rt = runtime(s);
    let show = |rt: &mut Runtime<State>, task: &BoxRef| {
        rt.state.open_task(task.clone());
        assert_eq!(opened(&rt.state).as_ref(), Some(task), "{:?}", list(&rt.state));
        rt.invalidate();
        rt.frame(rt.state.now + 0.3);
        rt.frame(rt.state.now + 0.6);
        key_starting(rt, "task-review-approvals~").expect("Review approvals")
    };
    let first = show(&mut rt, &one);
    assert_ne!(first, show(&mut rt, &other));

    // A press that began on one task's button ends on nothing once another is open.
    show(&mut rt, &one);
    let (x, y) = rt.find(&first).unwrap();
    rt.pointer_down(x, y);
    show(&mut rt, &other);
    rt.pointer_up(x, y);
    rt.frame(rt.state.now + 0.02);
    assert_ne!(rt.state.shell.page(), crate::features::shell::Page::NeedsYou);

    // The button on screen opens its own task's requests, on the Needs you page.
    let key = show(&mut rt, &one);
    let family = rt.state.selection.selected().cloned().expect("the manager");
    press(&mut rt, &key);
    assert_eq!(rt.state.shell.page(), crate::features::shell::Page::NeedsYou);
    let reviewed =
        rt.state.approvals.review().as_ref().map(|r| (r.item().key.host.clone(), r.item().sandbox().to_owned()));
    assert_eq!(reviewed, Some((one.host.clone(), one.id.clone())), "its own task's request");
    rt.state.close_approvals();
    rt.state.select(family);
    rt.state.open_task(one.clone());

    let bind = |s: &State| tasks::header(s, s.task_rail.pane().unwrap()).review.map(|r| (r.count, r.bind));
    let before = bind(&rt.state).unwrap();
    rt.state.open_task(other);
    let many = bind(&rt.state).unwrap();
    assert!(before.0 != many.0 && before.1 != many.1);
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
}

/// A services press drawn for an earlier opening of the tab is refused; the one on screen runs.
#[test]
fn a_services_press_from_an_earlier_tab_is_refused() {
    use crate::features::services::Slot;
    let target = BoxRef::new("demo", "demo-api");
    let mut s = rail();
    s.box_action(&target, "start", None);
    settle(&mut s, 1.0);
    let open = |s: &mut State, at: f64| {
        s.open_task(target.clone());
        s.pick_task_tab(TaskTab::Services);
        settle(s, at);
        s.task_services_key().expect("the Services tab is on screen")
    };
    let first = open(&mut s, 20.0);
    s.close_task_pane();
    let second = open(&mut s, 40.0);
    assert_ne!(first, second);
    // Jobs wait, so a read that begins is seen.
    s.jobs.set_inline(false);
    let refresh = |pane: &str| {
        json_action(&format!(
            r#"{{"type":"tasks","action":{{"op":"services","pane":"{pane}","action":{{"op":"refresh"}}}}}}"#
        ))
    };
    assert!(!s.services_in(Slot::Task).reading());
    apply(&mut s, refresh(&first), None);
    s.tick(s.now);
    assert!(!s.services_in(Slot::Task).reading(), "an earlier tab's press does nothing");
    apply(&mut s, refresh(&second), None);
    s.tick(s.now);
    assert!(s.services_in(Slot::Task).reading());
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
