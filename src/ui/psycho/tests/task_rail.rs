use super::*;

// The task rail's task list (`psycho/tasks/list.tsx`).

/// The demo's lead `demo-ui` with its task pane closed and the rail showing, plus `extra`
/// boxes (JSON, as the inventory lists them) edited in before the rail is read.
fn rail_with(edit: impl FnOnce(&mut Vec<crate::model::Sandbox>)) -> State {
    let mut s = demo("demo-ui", "services");
    s.prefs.inspector_open = false;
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

fn needs_you_rail() -> State {
    let mut s = rail();
    let client = crate::client::DemoClient::new(false);
    client.set_worker_approval_pending(true);
    *s.hosts[0].client_mut() = std::sync::Arc::new(client);
    s.refresh_approvals();
    s.tick(0.0);
    s
}

fn s_family(s: &State) -> std::rc::Rc<crate::work::Family> {
    s.selected_family().expect("the lead's family")
}

fn light(s: &mut State) {
    s.prefs.app_appearance = crate::theme::Appearance::Light;
}

#[test]
fn scene_task_rail() {
    let a11y = scene(rail());
    says(&a11y, &["Tasks · 1", "Native macOS workspace", "Services", "Review API pagination", "Issue #12"]);
    says(&a11y, &["acme/discobox #12"]);
    let family = s_family(&rail());
    let m = tasks::model(&rail(), &family, false);
    assert_eq!(m.work.iter().flat_map(|w| &w.tasks).next().map(|c| c.note.as_str()), Some("review · Stopped"));
    never_says(&a11y, &["No child boxes reported."]);
    assert!(scene(rail()).contains("work.task.demo-api"), "the task card is keyed by its box");
}

#[test]
fn scene_task_rail_states() {
    let a11y = scene(busy_rail());
    says(&a11y, &["Tasks · 4", "Issue #12", "PR #18", "PR #21", "acme/discobox PR #21", "../escape PR #10"]);
    says(&a11y, &["Bump the toolchain", "Update the docs", "Implement pagination"]);
    let s = busy_rail();
    let m = tasks::model(&s, &s_family(&s), false);
    let cards: Vec<_> = m.work.iter().flat_map(|w| &w.tasks).collect();
    let working = cards.iter().find(|c| c.key.id == "task-working").expect("the working task");
    assert!(working.note.starts_with("implement · "), "{}", working.note);
    assert_eq!(working.activity.as_deref(), Some("Writing the cursor tests"));
    assert!(working.working);
    let failed = cards.iter().find(|c| c.key.id == "task-failed").expect("the failed task");
    assert_eq!(failed.light, boxes::Light::Error);
    assert!(failed.activity.is_none());
    // A repository that isn't owner/name has a title and no links.
    let s = busy_rail();
    let m = tasks::model(&s, &s_family(&s), false);
    let escape = m.work.iter().find(|w| w.title.as_deref() == Some("../escape PR #10")).expect("the unsafe repository");
    assert!(escape.links.is_empty());
    let a11y = scene(rail_without_tasks());
    says(&a11y, &["Tasks · 0", "Issue #7", "No child boxes reported."]);
    // A lead with nothing to list draws no rail.
    let mut s = rail();
    s.hosts[0].boxes_mut().retain(|b| b.id != "demo-api");
    s.tick(0.0);
    never_says(&scene(s), &["Tasks · "]);
    // The rail needs the inspector closed.
    let mut s = rail();
    s.prefs.inspector_open = true;
    never_says(&scene(s), &["Tasks · "]);
    let a11y = scene(needs_you_rail());
    says(&a11y, &["Review API pagination"]);
}

#[test]
fn task_cards_open_tasks_and_services() {
    let mut rt = runtime(rail());
    press(&mut rt, "work.task.demo-api");
    assert_eq!(rt.state.task_rail.surface().pane().map(|p| p.target().clone()), Some(BoxRef::new("demo", "demo-api")));
    // Services shows the network pane, and closing it returns to the list.
    let mut rt = runtime(rail());
    press(&mut rt, "task-services");
    assert!(matches!(rt.state.task_rail.surface(), crate::features::task_rail::Surface::Network(_)));
    rt.state.toggle_task_services();
    assert!(matches!(rt.state.task_rail.surface(), crate::features::task_rail::Surface::Tasks));
    // The selected task's card is disabled and opens nothing.
    rt.state.selection.set_for_test(Some(BoxRef::new("demo", "demo-api")));
    rt.frame(rt.state.now + 0.5);
    assert!(rt.find("work.task.demo-api").is_none(), "a disabled card can't be pressed");
    apply(&mut rt.state, json_action(r#"{"type":"openTask","key":{"host":"demo","box":"demo-api"}}"#), None);
    assert!(rt.state.task_rail.surface().pane().is_none());
}

#[test]
fn task_actions_recheck_what_the_rail_shows() {
    // A box that isn't in the lead's family opens nothing.
    let mut s = rail();
    apply(&mut s, json_action(r#"{"type":"openTask","key":{"host":"demo","box":"demo-tests"}}"#), None);
    assert!(s.task_rail.surface().pane().is_none());
    // Nor does the lead itself.
    apply(&mut s, json_action(r#"{"type":"openTask","key":{"host":"demo","box":"demo-ui"}}"#), None);
    assert!(s.task_rail.surface().pane().is_none());
    // Without the rail showing, nothing runs.
    let mut s = rail();
    s.prefs.inspector_open = true;
    apply(&mut s, json_action(r#"{"type":"openTask","key":{"host":"demo","box":"demo-api"}}"#), None);
    apply(&mut s, json_action(r#"{"type":"toggleTaskServices"}"#), None);
    assert!(s.task_rail.surface().pane().is_none());
}

#[test]
fn task_links_open_only_the_works_own_pages() {
    let url = "https://github.com/acme/discobox/issues/12";
    assert_eq!(
        press_probe_view(rail(), "taskList", &format!(r#"{{ type: "openTaskLink", url: "{url}" }}"#))
            .take_url_requests(),
        vec![url.to_owned()]
    );
    for other in ["https://example.com/", "https://github.com/acme/discobox/issues/13", "file:///etc/passwd"] {
        assert!(
            press_probe_view(rail(), "taskList", &format!(r#"{{ type: "openTaskLink", url: "{other}" }}"#))
                .take_url_requests()
                .is_empty(),
            "{other} isn't one of the work's links"
        );
    }
    let pr = "https://github.com/acme/discobox/pull/18";
    assert_eq!(
        press_probe_view(busy_rail(), "taskList", &format!(r#"{{ type: "openTaskLink", url: "{pr}" }}"#))
            .take_url_requests(),
        vec![pr.to_owned()]
    );
}
