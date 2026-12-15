use super::*;
use crate::work::WorkState;

#[test]
fn worker_approval_rolls_up_to_its_lead_and_opens_the_task_review() {
    use crate::client::events::{BoxEvent, Update};

    let client = Arc::new(DemoClient::new(false));
    let studio = Host::new("studio", "Studio", "demo://", true, client.clone());
    let mut s = connected(vec![demo_host("local", "This Computer"), studio], Prefs::default());
    s.prefs.approval_notifications_enabled = false;
    s.prefs.scope = Some("local".into());
    s.select(r("demo-ui"));

    let worker = BoxRef::new("studio", "demo-api");
    let lead = BoxRef::new("studio", "demo-ui");
    let generation = s.host("studio").unwrap().generation();
    let send = |s: &mut State, now| {
        let event: BoxEvent = serde_json::from_value(serde_json::json!({
            "projectId":"demo", "sandboxId":"demo-api", "parentSandboxId":"demo-ui",
            "name":"Review API pagination", "state":"ready", "displayState":"stopped", "runtimeState":"stopped"
        }))
        .unwrap();
        let update = Update::Upsert(Box::new(event));
        s.apply(Msg::Host(Scope::new("studio", generation), HostMsg::Events(update)), now);
        s.tick(now + 0.5);
        s.tick(now + 0.5);
    };
    assert_eq!(s.approvals.count(), 0);

    client.set_worker_approval_pending(true);
    send(&mut s, 0.1);
    assert_eq!(s.active_host().unwrap().id(), "local");
    assert_eq!(s.approvals.count(), 1);
    assert_eq!(s.approvals.count_for_box("local", &worker.id), 0);
    assert_eq!(s.approvals.count_for_box(&lead.host, &lead.id), 0);

    s.prefs.scope = None;
    let family = s.inbox_families().into_iter().find(|f| f.lead.key() == ("studio", "demo-ui")).unwrap();
    assert_eq!(family.state(), work::WorkState::NeedsYou);
    let source = family.status_source();
    assert_eq!(source.key(), ("studio", "demo-api"));
    assert_eq!(source.activity.as_ref().unwrap().approvals, 1);
    assert_eq!(work::status_label(source), "Needs approval");

    s.open_lead(lead);
    s.open_task(worker.clone());
    s.tick(0.6);
    let mut runtime = rune::Runtime::new(s, crate::ui::view, (1350.0, 900.0), rune::Env::new(true, 1.0));
    runtime.frame(0.0);
    let tree = runtime.accessibility_json();
    fn find_button(node: &serde_json::Value) -> Option<&serde_json::Value> {
        if node["name"] == "Review approvals (1)" && node["role"] == "button" {
            return Some(node);
        }
        node["children"].as_array()?.iter().find_map(find_button)
    }
    let button = find_button(&tree).expect("worker approval review button in the task pane");
    let key = button["key"].as_str().unwrap();
    assert!(runtime.accessibility_action(key, rune::accesskit::Action::Click, None));
    runtime.frame(0.0);
    let s = &runtime.state;
    assert_eq!(s.approvals.box_scope().as_ref(), Some(&(worker.host, worker.id)));
    assert_eq!(s.approvals.rows().next().unwrap().key.id, "demo-worker-consent");

    runtime.state.close_approvals();
    client.set_worker_approval_pending(false);
    send(&mut runtime.state, 0.7);
    assert_eq!(runtime.state.approvals.count(), 0);
}

#[test]
fn audit_follows_deduplicates_filters_and_exports_a_demo_recording() {
    use crate::features::audit_tools::Part;
    let mut s = demo();
    s.select(r("demo-ui"));
    s.open_audit();
    s.tick(1.0);
    let audit = s.extras.audit.as_ref().unwrap();
    assert_eq!(audit.records.len(), 2);
    assert_eq!(audit.record().unwrap().source, "HTTP");
    s.tick(4.0);
    s.tick(4.1);
    assert_eq!(s.extras.audit.as_ref().unwrap().records.len(), 2);

    s.read_audit_body(Part::Response);
    s.tick(4.2);
    let preview = s.extras.audit.as_ref().unwrap().body.as_ref().unwrap();
    assert!(preview.value.as_ref().unwrap().as_ref().unwrap().contains("Offline recording"));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("recording.bin");
    std::fs::write(&path, "Existing recording").unwrap();
    s.save_audit_body(Part::Response, "demo-http", path.clone());
    s.tick(4.3);
    let contents = std::fs::read(&path).unwrap();
    assert_eq!(contents, br#"{"message":"Offline recording"}"#);

    s.extras.audit.as_mut().unwrap().query = TextEdit::new("Agent started");
    s.tick(5.0);
    assert_eq!(s.extras.audit.as_ref().unwrap().filtered().count(), 2);
    s.tick(5.2);
    assert_eq!(s.extras.audit.as_ref().unwrap().filtered().count(), 1);
    assert_eq!(s.extras.audit.as_ref().unwrap().record().unwrap().source, "Hooks");
    s.select(r("demo-api"));
    s.tick(5.3);
    assert!(s.extras.audit.is_none());
}

#[test]
fn manual_refresh_pauses_audit_follow_and_its_wake() {
    let mut s = demo();
    s.select(r("demo-ui"));
    s.open_audit();
    s.tick(1.0);
    assert!(s.extras_wake().is_some());

    s.prefs.discobox_refresh_policy.manual = true;
    s.tick(10.0);
    assert!(s.extras_wake().is_none());
    assert!(!s.extras.audit.as_ref().unwrap().loading);
    s.read_audit(false);
    assert!(s.extras.audit.as_ref().unwrap().loading);
    s.tick(10.1);

    s.prefs.discobox_refresh_policy.manual = false;
    assert!(s.extras_wake().is_some());
    s.tick(20.0);
    assert!(s.extras.audit.as_ref().unwrap().loading);
}

#[test]
fn tools_open_a_demo_review_and_another_agent_beside_the_current_box() {
    let mut s = demo();
    s.select(r("demo-ui"));
    s.open_tools();
    s.tick(0.1);
    let t = s.extras.tools.as_mut().unwrap();
    assert_eq!(t.tools.len(), 3);
    t.base = TextEdit::new("--bad-option");
    t.head = TextEdit::new("feature");
    assert!(!t.can_review());
    t.base = TextEdit::new("main");
    s.launch_tool(Some("ai.discobox.diff"), true);
    for _ in 0..4 {
        s.tick(0.2);
    }
    let session = s.extras.session.as_ref().unwrap();
    assert_eq!(session.exec.title(), "Changes");
    assert_eq!(session.exec.metadata["review"], "true");
    assert!(session.screen.is_some());
    assert_eq!(s.selection.selected(), Some(&r("demo-ui")));

    s.open_tools();
    s.tick(0.3);
    s.launch_tool(None, false);
    for _ in 0..3 {
        s.tick(0.4);
    }
    assert!(s.extras.session.as_ref().unwrap().exec.is_harness());
    assert_eq!(s.selection.selected(), Some(&r("demo-ui")));
}

#[test]
fn pool_resources_include_children_missing_from_the_event_inventory() {
    use crate::client::events::Update;
    use crate::resources::{GIB, Sort};

    let mut s = demo();
    s.box_action(&r("demo-api"), "start", None);
    for _ in 0..3 {
        s.tick(1.0);
    }
    let lead = serde_json::from_value(serde_json::json!({
        "projectId": "demo", "sandboxId": "demo-ui", "name": "demo-ui",
        "state": "ready", "displayState": "running", "runtimeState": "running"
    }))
    .unwrap();
    s.apply(
        Msg::Host(
            Scope::new("local", s.hosts[0].generation()),
            HostMsg::Events(Update::Replace([("demo-ui".into(), lead)].into())),
        ),
        1.0,
    );
    assert!(s.find_box(&r("demo-api")).is_none());

    s.open_pool_resources("local");
    s.tick(1.0);
    let boxes = s.resource_boxes();
    assert_eq!(boxes.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["demo-api", "demo-ui"]);
    let resources = s.pool_resources.as_ref().unwrap();
    assert_eq!(resources.lead_title(boxes[0]), Some(boxes[1].title()));
    assert_eq!(Sort::Disk.reading(boxes[0]), Some(5.0 * GIB));
    assert_eq!(Sort::Cpu.reading(boxes[0]), Some(0.6));
    assert_eq!(Sort::Memory.reading(boxes[0]), Some(GIB));
    let mut pool = resources.snapshot.pools.iter().find(|p| p.id == "local").unwrap().clone();
    // Older reports only contain the pool service readings.
    pool.resources.as_object_mut().unwrap().remove("total");
    assert!((pool.total(Sort::Cpu, &boxes).unwrap() - 2.0).abs() < 1e-9);
    assert_eq!(pool.total(Sort::Memory, &boxes), Some(4.0 * GIB));
    for sort in [Sort::Cpu, Sort::Memory] {
        s.pool_resources.as_mut().unwrap().sort = sort;
        assert_eq!(s.resource_boxes()[0].id, "demo-ui");
    }

    s.toggle_resource_box("demo-api".into());
    s.review_pool_action(false);
    assert!(matches!(
        &s.pool_resources.as_ref().unwrap().confirm,
        Some(crate::features::pool_resources::Confirm::Stop(ids)) if ids == &["demo-api"]
    ));
    s.commit_pool_action();
    for _ in 0..3 {
        s.tick(2.0);
    }
    let boxes = s.resource_boxes();
    assert!(boxes.iter().any(|b| b.id == "demo-api" && !b.is_running()));
    assert!(boxes.iter().any(|b| b.id == "demo-ui" && b.is_running()));
    assert!(s.find_box(&r("demo-api")).is_none());

    s.choose_resource_pool("remote".into());
    assert!(s.resource_boxes().iter().any(|b| b.id == "demo-tests"));
    // Archive through the demo client while the event inventory still omits the row.
    let client = &s.host("local").unwrap().transport();
    client
        .perform(&Request::new(Operation::BoxAction).project("demo").sandbox("demo-tests").action("archive"))
        .unwrap();
    s.read_pool_resources();
    s.tick(2.0);
    assert!(s.resource_boxes().iter().all(|b| b.id != "demo-tests"));
}

#[test]
fn parent_grouping_nests_children() {
    let mut s = demo();
    s.prefs.box_grouping = Grouping::Parent;
    let depths: Vec<(String, usize)> = s
        .sidebar_rows()
        .iter()
        .filter_map(|r| match r {
            SidebarRow::Box { b, depth, .. } => Some((b.id.clone(), *depth)),
            _ => None,
        })
        .collect();
    let ui = depths.iter().position(|(id, _)| id == "demo-ui").unwrap();
    assert_eq!(depths[ui + 1], ("demo-api".to_string(), 1));
}

#[test]
fn collapsed_groups_are_keyed_by_scope_and_grouping() {
    let mut s = demo();
    let group = match &s.sidebar_rows()[0] {
        SidebarRow::Group { name, .. } => name.clone(),
        _ => panic!("expected a group"),
    };
    s.toggle_group(&group);
    assert_eq!(s.prefs.collapsed_computer_repository_groups, vec![format!("all\nrepository\n\n{group}")]);
    assert!(matches!(&s.sidebar_rows()[0], SidebarRow::Group { collapsed: true, .. }));
    s.set_grouping(Grouping::State);
    assert!(s.sidebar_rows().iter().all(|r| !matches!(r, SidebarRow::Group { collapsed: true, .. })));
}

#[test]
fn tag_filters_match_all_or_any() {
    let mut s = demo();
    s.toggle_tag_filter("branch");
    assert_eq!(s.visible_boxes().len(), 1);
    s.toggle_tag_filter("no-such-tag");
    assert_eq!(s.visible_boxes().len(), 0);
    s.sidebar.set_tag_match_all(false);
    assert_eq!(s.visible_boxes().len(), 1);
}

#[test]
fn natural_order() {
    let mut v = vec!["box 10", "Box 2", "box 1"];
    v.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(v, vec!["box 1", "Box 2", "box 10"]);
}

#[test]
fn the_chooser_ranks_filters_and_opens() {
    let mut s = demo();
    s.open_chooser();
    let rows = s.chooser_rows();
    assert!(!rows.is_empty());
    assert!(rows.windows(2).all(|w| w[0].rank <= w[1].rank));
    assert!(rows.iter().all(|r| !r.b.is_archived()));
    let first = BoxRef { host: rows[0].host.id().to_owned(), id: rows[0].b.id.clone() };
    let second = BoxRef { host: rows[1].host.id().to_owned(), id: rows[1].b.id.clone() };
    drop(rows);
    s.chooser.clear_highlight();
    s.chooser_move(1);
    assert_eq!(s.chooser.highlight(), Some(&second));
    s.chooser_move(-5);
    assert_eq!(s.chooser.highlight(), Some(&first));
    s.chooser.set_query("no-such-box-anywhere");
    assert!(s.chooser_rows().is_empty());
    s.chooser_choose();
    assert!(s.chooser.is_open(), "nothing to open keeps the chooser open");
    s.chooser.set_query("");
    s.chooser_choose();
    assert!(!s.chooser.is_open());
    assert_eq!(s.selection.selected(), Some(&first));
}

#[test]
fn work_families_are_shared_until_their_inputs_change() {
    use std::rc::Rc;

    let mut s = demo();
    s.select(r("demo-ui"));
    let initial = s.work_families();
    assert!(Rc::ptr_eq(&initial, &s.work_families()));
    s.sidebar.search_mut().replace_text("pagination");
    assert_eq!(s.inbox_families().len(), 1);
    assert!(Rc::ptr_eq(&initial, &s.work_families()));

    let mut host = s.edit_host_inventory("local").unwrap();
    host.boxes_mut().iter_mut().find(|b| b.id == "demo-ui").unwrap().display_name = "Renamed lead".into();
    assert_eq!(s.selected_family().unwrap().lead.title(), "Renamed lead");
    assert!(!Rc::ptr_eq(&initial, &s.work_families()));
    let inventory_changed = s.work_families();

    s.approvals.bump_revision();
    assert!(!Rc::ptr_eq(&inventory_changed, &s.work_families()));
    let approvals_changed = s.work_families();
    s.prefs.scope = Some("local".into());
    assert!(!Rc::ptr_eq(&approvals_changed, &s.work_families()));

    let scoped = s.work_families();
    s.report_deadline.set(Some((s.hosts.revision(), crate::activity::now() - 1.0)));
    assert!(s.tick(s.now));
    assert!(!Rc::ptr_eq(&scoped, &s.work_families()));
}

#[test]
fn sidebar_search_index_resolves_stale_positions_by_identity() {
    let mut s = demo();
    s.sidebar.search_mut().replace_text("pagination");
    assert_eq!(s.visible_boxes()[0].1.id, "demo-api");
    s.hosts[0].boxes_mut().reverse();
    assert_eq!(s.visible_boxes()[0].1.id, "demo-api");
    s.hosts[0].boxes_mut().retain(|b| b.id != "demo-api");
    assert!(s.visible_boxes().is_empty());
}

#[test]
fn sidebar_search_index_reuses_order_and_invalidates_on_inventory_edits() {
    let mut s = demo();
    s.sidebar.search_mut().replace_text("THIS COMPUTER pagINATion");
    let ids = |s: &State| s.visible_boxes().into_iter().map(|(_, b)| b.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&s), ["demo-api"]);
    let revision = s.sidebar.index_revision().unwrap();
    s.sidebar.search_mut().replace_text("this computer");
    assert!(ids(&s).len() > 1);
    assert_eq!(s.sidebar.index_revision().unwrap(), revision);

    let mut host = s.edit_host_inventory("local").unwrap();
    *host.name_mut() = "Renamed computer".into();
    assert!(ids(&s).is_empty());
    s.sidebar.search_mut().replace_text("RENAMED pagination");
    assert_eq!(ids(&s), ["demo-api"]);
}

#[test]
fn memoized_views_update_for_selection_filters_and_inspector_tabs() {
    use rune::{Env, Runtime};

    let mut s = demo();
    s.select(r("demo-ui"));
    s.prefs.inspector_open = true;
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.find("workspace-header").is_some());
    assert!(rt.find("lead-local-demo-ui").is_some());
    rt.state.sidebar.search_mut().replace_text("no matching box");
    rt.state.toggle_files();
    rt.state.set_inspector_section("box");
    rt.invalidate();
    rt.frame(0.0);
    assert!(rt.find("lead-local-demo-ui").is_none());
    assert!(rt.find("inspector-body").is_some());
    assert!(
        rt.elements()
            .iter()
            .any(|e| { e.key.as_deref() == Some("workspace-files") && e.label.as_deref() == Some("Terminal") })
    );
}

#[test]
fn long_new_box_prompt_grows_clips_and_scrolls_inside_the_sheet() {
    use rune::runtime::ElementInfo;
    use rune::{Env, Ime, Key, KeyEvent, Mods, Runtime};

    fn element(rt: &Runtime<State>, key: &str) -> ElementInfo {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap()
    }

    let mut s = demo();
    s.open_new_box();
    s.tick(0.0);
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    let settle = |rt: &mut Runtime<State>| {
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
    };
    let viewport = |rt: &Runtime<State>| element(rt, "new-box-prompt-scroll");
    let prompt = |rt: &Runtime<State>| element(rt, "new-box-prompt");
    let bottom = |r: [f32; 4]| r[1] + r[3];

    settle(&mut rt);
    let empty = viewport(&rt).rect;
    let x = empty[0] + 20.0;
    let y = bottom(empty) - 10.0;
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert!(prompt(&rt).focused);

    rt.ime(Ime::Commit("Review the workspace setup and document the steps to run the demo. ".repeat(8)));
    settle(&mut rt);
    let grown = viewport(&rt).rect[3];
    assert!(grown > empty[3], "soft-wrapped text grows the prompt");

    rt.ime(Ime::Commit("\nReview each step with a clean workspace.".repeat(24)));
    settle(&mut rt);
    let scroller = viewport(&rt);
    let input = prompt(&rt);
    assert!(scroller.rect[3] > grown && scroller.rect[3] <= 200.0);
    assert!(scroller.clips && scroller.scroll_axes == [false, true]);
    assert!(input.rect[3] > scroller.rect[3]);
    assert!(input.visible[1] >= scroller.rect[1] - 1.0 && bottom(input.visible) <= bottom(scroller.rect) + 1.0);
    assert!(input.scrolled[1] > scroller.scrolled[1]);

    let manager = element(&rt, "new-box-manager").rect;
    let [x, y, w, h] = scroller.visible;
    rt.wheel(x + w / 2.0, y + h / 2.0, 60.0);
    settle(&mut rt);
    assert!(prompt(&rt).scrolled[1] < input.scrolled[1]);
    assert_eq!(element(&rt, "new-box-manager").rect, manager);

    rt.ime(Ime::Commit("!".into()));
    settle(&mut rt);
    let caret = prompt(&rt).caret.unwrap();
    let visible = viewport(&rt).visible;
    assert!(caret[1] >= visible[1] - 1.0 && bottom(caret) <= bottom(visible) + 1.0);
    assert_eq!(viewport(&rt).rect[3], scroller.rect[3]);
    rt.key(KeyEvent { key: Key::Left, mods: Mods { shift: true, ..Mods::default() } });
    settle(&mut rt);
    let edit = &rt.state.new_box.as_ref().unwrap().prompt;
    let (start, end) = edit.range();
    assert_eq!(&edit.text[start..end], "!");

    let (x, y) = rt.find("new-box-repository").unwrap();
    rt.wheel(x, y, -150.0);
    settle(&mut rt);
    assert!(element(&rt, "new-box-manager").rect[1] < manager[1]);
    assert!(element(&rt, "new-box-secrets").visible[3] > 0.0);
}

#[test]
fn the_inbox_groups_leads_and_filters_by_state_and_search() {
    let mut s = demo();
    let all = s.inbox_families();
    let leads: Vec<&str> = all.iter().map(|f| f.lead.b.id.as_str()).collect();
    assert_eq!(leads, ["demo-tests", "demo-ui", "demo-manager"], "needs you first, then working");
    let ui = &all[1];
    assert_eq!((ui.state(), ui.task_count()), (WorkState::Working, 1));
    assert_eq!(ui.work.iter().find(|w| w.id.issue == Some(12)).unwrap().title(), "acme/discobox #12");
    drop(all);
    s.sidebar.set_inbox_filter(InboxFilter::NeedsYou);
    assert_eq!(s.inbox_families().len(), 1);
    s.sidebar.set_inbox_filter(InboxFilter::All);
    *s.sidebar.search_mut() = TextEdit::new("pagination");
    let found = s.inbox_families();
    assert_eq!(found.len(), 1, "a child's match keeps its lead");
    assert_eq!(found[0].lead.b.id, "demo-ui");
}

#[test]
fn the_chooser_opens_a_stopped_box_on_its_saved_screen() {
    let mut s = demo();
    s.select(r("demo-ui"));
    s.open_chooser();
    s.chooser_pick(r("demo-api"));
    settle_terminal(&mut s);

    assert!(!s.chooser.is_open());
    assert_eq!(s.selection.selected(), Some(&r("demo-api")));
    assert_eq!(s.selected_box().unwrap().1.lifecycle(), Lifecycle::Stopped);
    assert!(s.details.current().unwrap().screen.as_ref().unwrap().exited);
}

/// A report read over a connection that was replaced before it answered says nothing of the fresh
/// cache: it doesn't fill it, and doesn't clear the busy flag of the read that is on now.
#[test]
fn a_report_read_from_a_replaced_connection_does_not_land_in_the_fresh_cache() {
    use crate::features::managers::Managers;
    let mut s = State::new(vec![demo_host("local", "This Computer")], Prefs::default());
    let target = r("demo-api");
    let generation = s.host("local").unwrap().generation();
    s.managers.set_empty_for_test(&target, generation);
    s.managers.set_reading_for_test(&target);
    s.update_managers(Managers::reply_for_test(&target, generation.wrapping_sub(1), "old.md"));
    let files = s.managers.files(&target).unwrap();
    assert!(files.reports.is_empty() && files.latest.is_none(), "the old material wasn't published");
    // The read on the live connection is taken.
    s.update_managers(Managers::reply_for_test(&target, generation, "new.md"));
    assert_eq!(s.managers.files(&target).unwrap().reports.len(), 1);
}
