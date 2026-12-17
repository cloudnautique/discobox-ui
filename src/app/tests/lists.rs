use super::*;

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
fn natural_order() {
    let mut v = vec!["task 10", "Task 2", "task 1"];
    v.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(v, vec!["task 1", "Task 2", "task 10"]);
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

/// The Changes chord (leader v) opens the Changes tool for the selected box: the Tools sheet
/// opens, and the tool launches once the catalog has it.
#[test]
fn the_changes_chord_opens_the_changes_tool() {
    let mut s = demo();
    s.select(r("demo-ui"));
    let mut tx = rune::Tx::default();
    crate::input::run_command(&mut s, crate::keys::Command::Changes, &mut tx);
    for t in 0..4 {
        s.tick(0.1 * f64::from(t));
    }
    let session = s.extras.session.as_ref().expect("a Changes session");
    assert_eq!(session.exec.title(), "Changes");
    assert!(session.exec.metadata.get("review").is_none_or(|r| r != "true"), "not a review");
    assert!(s.extras.tools.is_none(), "the sheet closes once the tool opens");
    assert!(s.notice.as_ref().is_none_or(|(m, _)| !m.contains("isn’t available")));

    // A stopped box opens nothing: the sheet stays and says why.
    let mut s = demo();
    s.select(r("demo-api"));
    crate::input::run_command(&mut s, crate::keys::Command::Changes, &mut tx);
    for t in 0..4 {
        s.tick(0.1 * f64::from(t));
    }
    assert!(s.extras.session.is_none());
    let tools = s.extras.tools.as_ref().expect("the sheet stays open");
    assert_eq!(tools.error.as_deref(), Some("Select a running task."));
}
