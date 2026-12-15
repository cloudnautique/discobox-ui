use super::*;

#[test]
fn new_box_creates_and_opens_a_demo_manager_with_the_selected_repository() {
    let mut s = demo();
    s.open_new_box();
    s.tick(0.0);

    let d = s.new_box.as_mut().unwrap();
    assert_eq!(d.pool, "local");
    assert_eq!(d.harness, "demo-harness");
    d.repository = TextEdit::new(" example/project ");
    d.prompt = TextEdit::new("Review the new layout.");
    d.manager = new_box::ManagerAccess::On;
    d.pool = "remote".into();
    assert!(s.new_box.as_ref().unwrap().create_blocker(&s).is_some());
    s.create_new_box();
    assert!(!s.new_box.as_ref().unwrap().creating);

    let d = s.new_box.as_mut().unwrap();
    d.pool = "local".into();
    d.add_secret();
    d.secrets[0].environment = TextEdit::new("OBOT_MCP_TOKEN");
    d.secrets[0].host = TextEdit::new("HTTPS://mcp.example.com");
    d.secrets[0].token = TextEdit::new("fixture-token");
    assert!(s.new_box.as_ref().unwrap().create_blocker(&s).is_some());

    let d = s.new_box.as_mut().unwrap();
    d.secrets[0].host = TextEdit::new("MCP.EXAMPLE.COM");
    let payload = d.secret_payload().unwrap().unwrap();
    assert_eq!(payload["secrets"][0]["host"], "mcp.example.com");
    s.create_new_box();
    s.create_new_box();
    for _ in 0..4 {
        s.tick(1.0);
    }
    assert!(s.new_box.is_none());
    let (_, b) = s.selected_box().unwrap();
    assert_eq!(b.id, "demo-new-1");
    assert_eq!(b.discobox_api, Some(true));
    assert_eq!(b.repository().as_deref(), Some("example/project"));
    assert_eq!(s.hosts[0].boxes().len(), 7);
    let screen = s.details.current().unwrap().screen.as_ref().unwrap();
    assert!(screen.lines.iter().any(|line| line.contains("Review the new layout.")));
}

#[test]
fn new_box_on_iroh_dispatches_an_empty_box() {
    use crate::client::Client;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct RemoteFixture {
        demo: DemoClient,
        reject_first: AtomicBool,
    }

    impl Client for RemoteFixture {
        fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
            if request.operation == Operation::CreateBox {
                assert_eq!(request.repository.as_deref(), Some(""));
                assert_eq!(request.project_id.as_deref(), Some("demo"));
                assert_eq!(request.harness_id.as_deref(), Some("demo-harness"));
                assert_eq!(request.pool_id.as_deref(), Some("local"));
                assert_eq!(request.prompt.as_deref(), Some("Set up a workspace."));
                if self.reject_first.swap(false, Ordering::Relaxed) {
                    return Err(ClientError::new("The selected pool is no longer accepting boxes."));
                }
            }
            self.demo.perform(request)
        }
    }

    let address = "discobox://d1-dtztd73-fe72z95-54a1b3e-nfj0xh3-dw4rebf-6ep2hhn-ebaqm88-eewbp0v";
    assert!(matches!(crate::net::endpoint::Endpoint::parse(address), Ok(crate::net::endpoint::Endpoint::Iroh { .. })));
    let client = Arc::new(RemoteFixture { demo: DemoClient::new(false), reject_first: AtomicBool::new(true) });
    let mut s = connected(vec![Host::new("lab", "Lab", address, false, client)], Prefs::default());
    s.open_new_box();
    s.tick(0.0);

    let d = s.new_box.as_mut().unwrap();
    d.repository = TextEdit::new("  ");
    d.prompt = TextEdit::new("Set up a workspace.");
    let mut runtime = rune::Runtime::new(s, crate::ui::view, (1350.0, 900.0), rune::Env::new(true, 1.0));
    let click_create = |runtime: &mut rune::Runtime<State>| {
        let (x, y) = runtime.find("new-box-create").unwrap();
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(0.01);
    };
    runtime.frame(0.0);
    click_create(&mut runtime);
    assert!(runtime.state.new_box.as_ref().unwrap().creating);
    runtime.update(|s, _| {
        s.tick(0.1);
    });
    runtime.frame(0.01);
    assert!(runtime.accessibility_json().to_string().contains("The selected pool is no longer accepting boxes."));
    click_create(&mut runtime);
    assert!(runtime.state.new_box.as_ref().unwrap().creating);
    click_create(&mut runtime);
    let s = &mut runtime.state;
    for _ in 0..4 {
        s.tick(1.0);
    }
    assert!(s.new_box.is_none());
    let (host, box_) = s.selected_box().unwrap();
    assert_eq!(host.id(), "lab");
    assert_eq!(box_.id, "demo-new-1");
    assert_eq!(host.boxes().len(), 7);
}

/// A box created with a repository sits in `awaiting_source` while the server takes it. The
/// fixture answers like a server: the create names the source, and delivery is a request of
/// its own whose failure the box then says.
#[test]
fn new_box_with_a_repository_delivers_its_source_and_says_why_it_could_not() {
    use crate::client::Client;
    use serde_json::json;
    use std::sync::Mutex;

    type Seen = (Operation, Option<String>, Option<String>);

    struct Server {
        demo: DemoClient,
        seen: Mutex<Vec<Seen>>,
        delivery: Mutex<std::collections::VecDeque<crate::client::Result<()>>>,
    }

    impl Client for Server {
        fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
            self.seen.lock().unwrap().push((request.operation, request.repository.clone(), request.sandbox_id.clone()));
            match request.operation {
                Operation::CreateBox => {
                    let mut b: serde_json::Value = serde_json::from_slice(&self.demo.perform(request)?).expect("box");
                    b["config"]["source"] = json!({"kind": "git", "slug": "project", "delivery": "cache", "url": "https://example.test/o/project.git"});
                    b["runtime"] = json!({"state": "awaiting_source"});
                    Ok(serde_json::to_vec(&b).unwrap())
                }
                Operation::DeliverSource => {
                    self.delivery.lock().unwrap().pop_front().expect("one delivery").map(|()| b"{}".to_vec())
                }
                // The inventory a refresh reads still has the box waiting for its source.
                Operation::Sandboxes => {
                    let mut list: serde_json::Value =
                        serde_json::from_slice(&self.demo.perform(request)?).expect("list");
                    for b in list["sandboxes"].as_array_mut().unwrap() {
                        if b["id"] == "demo-new-1" {
                            b["runtime"] = json!({"state": "awaiting_source"});
                        }
                    }
                    Ok(serde_json::to_vec(&list).unwrap())
                }
                _ => self.demo.perform(request),
            }
        }
    }

    for (outcome, failure) in [
        (Ok(()), None),
        (
            Err(ClientError::new("git.example.test/o/project.git needs Git credentials to be read.")),
            Some(
                "box demo-new-1 was created but source delivery failed; do not create again: git.example.test/o/project.git needs Git credentials to be read.",
            ),
        ),
    ] {
        let server = Arc::new(Server {
            demo: DemoClient::new(false),
            seen: Mutex::new(Vec::new()),
            delivery: Mutex::new([outcome].into()),
        });
        let address = "discobox://d1-dtztd73-fe72z95-54a1b3e-nfj0xh3-dw4rebf-6ep2hhn-ebaqm88-eewbp0v";
        let mut s = connected(vec![Host::new("lab", "Lab", address, false, server.clone())], Prefs::default());
        s.open_new_box();
        s.tick(0.0);
        s.new_box.as_mut().unwrap().repository = TextEdit::new(" example/project@main ");
        assert_eq!(s.new_box.as_ref().unwrap().create_blocker(&s), None);
        s.create_new_box();
        for _ in 0..4 {
            s.tick(1.0);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let target = BoxRef::new("lab", "demo-new-1");
        let (_, created) = s.selected_box().unwrap();
        assert!(created.is_awaiting_source());
        let seen = server.seen.lock().unwrap().clone();
        let create = seen.iter().find(|(op, ..)| *op == Operation::CreateBox).unwrap();
        assert_eq!(create.1.as_deref(), Some("example/project@main"));
        let delivery = seen.iter().find(|(op, ..)| *op == Operation::DeliverSource).unwrap();
        assert_eq!(delivery.2.as_deref(), Some("demo-new-1"));
        match failure {
            None => {
                assert!(!s.source_deliveries.contains_key(&target));
                let (_, b) = s.selected_box().unwrap();
                assert_eq!(s.preparation_status(&target, b).as_deref(), Some("waiting for source delivery"));
            }
            Some(message) => {
                let (_, b) = s.selected_box().unwrap();
                assert_eq!(s.preparation_status(&target, b).as_deref(), Some(message));
            }
        }
    }
}

#[test]
fn bulk_actions_archive_and_purge_only_after_exact_confirmation() {
    use crate::features::boxes::Action;
    let mut s = demo();
    let targets = vec![r("demo-ui"), r("demo-api")];
    s.open_box_action(Action::Purge, targets.clone());
    assert!(s.action_sheet().is_none());

    s.open_box_action(Action::Archive, targets.clone());
    s.submit_action_sheet();
    s.tick(0.1);
    assert_eq!(s.action_sheet().unwrap().progress, 1);
    for _ in 0..4 {
        s.tick(0.2);
    }
    assert_eq!(s.boxes.take_sheet().unwrap().summary.unwrap().accepted, 2);
    assert!(targets.iter().all(|t| s.host("local").unwrap().find(&t.id).unwrap().is_archived()));
    // Archiving takes a moment on a server, and a purge is refused until it is over.
    s.open_box_action(Action::Purge, targets.clone());
    assert!(s.action_sheet().is_none(), "not while archiving");
    for _ in 0..4 {
        s.refresh_host("local");
        s.tick(0.25);
    }

    s.open_box_action(Action::Purge, targets.clone());
    *s.boxes.sheet_input().unwrap() = TextEdit::new("delete");
    s.submit_action_sheet();
    assert!(!s.action_sheet().unwrap().working());
    *s.boxes.sheet_input().unwrap() = TextEdit::new("DELETE");
    s.submit_action_sheet();
    for _ in 0..4 {
        s.tick(0.3);
    }
    assert!(s.action_sheet().is_none());
    assert!(targets.iter().all(|t| s.host("local").unwrap().find(&t.id).is_none()));
}

#[test]
fn rename_is_validated_and_transitioning_boxes_reject_actions() {
    use crate::features::boxes::Action;
    let mut s = demo();
    let id = r("demo-ui");
    s.open_box_action(Action::Rename, vec![id.clone()]);
    *s.boxes.sheet_input().unwrap() = TextEdit::new("é".repeat(65));
    s.submit_action_sheet();
    assert!(!s.action_sheet().unwrap().working());

    *s.boxes.sheet_input().unwrap() = TextEdit::new("  Render preview  ");
    s.submit_action_sheet();
    for _ in 0..3 {
        s.tick(1.0);
    }
    assert_eq!(s.box_title(&id), "Render preview");
    assert!(s.action_sheet().is_none());

    let box_ = s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == id.id).unwrap();
    box_.runtime.display_state = Some("archiving".into());
    assert!(Action::ALL.into_iter().all(|a| !s.can_box_action(&id, a)));
    s.archive_via_sheet(&[id]);
    assert!(s.boxes.pending().is_empty());
}

#[test]
fn an_archive_is_only_asked_for_with_a_confirmation_the_effect_for_it_carries() {
    use crate::cx::Effect;
    use crate::features::boxes::{Destruction, Reason};
    let mut s = demo();
    let id = r("demo-ui");
    // A plain box-action effect can't archive or purge.
    s.apply_one_effect(Effect::BoxAction(id.clone(), "archive"));
    s.apply_one_effect(Effect::BoxAction(id.clone(), "purge"));
    assert!(s.boxes.pending().is_empty() && s.action_sheet().is_none());
    // One that carries a sanctioned reason does not either, unless the ledger holds that this
    // desktop made the box: a tag, a name or a pref is not that.
    s.apply_one_effect(Effect::Destroy(Destruction::automatic(vec![id.clone()], Reason::GettingStarted)));
    assert!(s.boxes.pending().is_empty(), "no ledger entry, no archive");
    // The wrong purpose isn't it either.
    let address = s.host("local").unwrap().server_key();
    s.ledger.record(&address, &id.id, crate::ledger::Purpose::Signin);
    s.apply_one_effect(Effect::Destroy(Destruction::automatic(vec![id.clone()], Reason::GettingStarted)));
    assert!(s.boxes.pending().is_empty(), "a sign-in record doesn't authorise a Getting started archive");
    s.ledger.record(&address, &id.id, crate::ledger::Purpose::Onboarding);
    s.apply_one_effect(Effect::Destroy(Destruction::automatic(vec![id.clone()], Reason::GettingStarted)));
    assert_eq!(s.boxes.pending(), [(id, "archive".to_owned())]);
}

#[test]
fn task_changes_uses_the_box_diff_and_reads_saved_output_after_stop() {
    use rune::{Env, Runtime};
    use task_rail::{Changes, Tab};

    // The fixture uses the same server-shaped client path without opening a connection.
    let (mut s, client) = live_terminal_fixture_with_prefs(Prefs::default());
    let lead = r("demo-ui");
    let child = r("demo-api");
    s.open_lead(lead.clone());
    s.open_task(child.clone());
    s.pick_task_tab(Tab::Changes);
    settle_terminal(&mut s);
    assert!(!client.operations(&child.id).contains(&Operation::OpenTool));

    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    let changes = |s: &State| match &s.task_rail.surface.pane().unwrap().changes {
        Changes::Session(session) => session.screen.clone().unwrap(),
        _ => panic!("expected a diff session"),
    };
    assert!(changes(&s).lines.iter().any(|line| line == "+ Verify API pagination."));
    assert!(s.extras.session.is_none());
    assert_eq!(s.selection.selected(), Some(&lead));

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(1.0);
    assert!(rt.find("task-changes-session").is_some());
    rt.state.box_action(&child, "stop", None);
    settle_terminal(&mut rt.state);
    rt.state.close_task_pane();
    rt.state.open_task(child.clone());
    rt.state.pick_task_tab(Tab::Changes);
    settle_terminal(&mut rt.state);
    assert!(changes(&rt.state).exited);
    assert_eq!(client.operations(&child.id).iter().filter(|op| **op == Operation::OpenTool).count(), 1);
    rt.frame(1.1);
    assert!(rt.find("start-task").is_some());
    assert!(rt.find("task-changes-session").is_some());
}

#[test]
fn task_services_opens_and_copies_the_workers_ports() {
    use crate::features::services::Slot;
    use rune::{Env, Runtime};
    use task_rail::Tab;

    let (mut s, client) = live_terminal_fixture_with_prefs(Prefs::default());
    let lead = r("demo-ui");
    let child = r("demo-api");
    s.open_lead(lead.clone());
    s.open_task(child.clone());
    s.pick_task_tab(Tab::Services);
    settle_terminal(&mut s);
    assert!(!client.operations(&child.id).iter().any(|op| matches!(op, Operation::Sandbox | Operation::Services)));
    assert!(s.services_in(Slot::Task).ports().next().is_none());

    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    let task_services = s.services_in(Slot::Task);
    assert!(task_services.is_for(&child.host, &child.id));
    assert_eq!(task_services.rows().len(), 2);
    let task_http = task_services.ports().find(|f| f.report.port == 5173).unwrap().address();
    let task_tcp = task_services.ports().find(|f| f.report.port == 5432).unwrap();
    let task_address = task_tcp.address();
    let task_https = task_tcp.url("https").unwrap();
    assert!(s.services.workspace().is_for(&lead.host, &lead.id));
    assert_ne!(task_http, s.services.workspace().ports().find(|f| f.report.port == 5173).unwrap().address());

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    rt.frame(1.0);
    let click = |rt: &mut Runtime<State>, key, at| {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(at);
    };
    click(&mut rt, "port-5173-false/open", 1.01);
    assert_eq!(rt.take_url_requests(), [task_http]);
    click(&mut rt, "port-5432-false/open", 1.02);
    assert!(rt.popup_menu().unwrap().find("copy").is_some());
    rt.resolve_popup(Some("https")).unwrap();
    rt.frame(1.03);
    assert_eq!(rt.take_url_requests(), [task_https]);
    click(&mut rt, "port-5432-false/open", 1.04);
    rt.resolve_popup(Some("copy")).unwrap();
    rt.frame(1.05);
    assert_eq!(clipboard.content().unwrap().text(), task_address);
    assert_eq!(rt.state.selection.selected(), Some(&lead));

    rt.state.box_action(&child, "stop", None);
    settle_terminal(&mut rt.state);
    assert_eq!(rt.state.services_in(Slot::Task).rows().len(), 2);
    assert!(rt.state.services_in(Slot::Task).ports().next().is_none());
    assert!(!rt.state.find_box(&child).unwrap().has_running_runtime());
    rt.invalidate();
    rt.frame(1.1);
    assert!(rt.find("start-task").is_some());
}

#[test]
fn task_services_say_finding_ports_until_the_workers_services_arrive() {
    use crate::features::services::Slot;
    use rune::{Env, Runtime};
    use task_rail::Tab;

    let (mut s, _client) = live_terminal_fixture_with_prefs(Prefs::default());
    let child = r("demo-api");
    s.open_lead(r("demo-ui"));
    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    s.open_task(child.clone());
    s.pick_task_tab(Tab::Services);
    settle_terminal(&mut s);
    // Reopen the worker's pane with the services read still in flight. Its forwards come
    // back at once; its services take a round trip.
    s.close_task_pane();
    s.tick(2.0);
    s.open_task(child.clone());
    s.pick_task_tab(Tab::Services);
    s.jobs.set_inline(false);
    s.tick(3.0);
    assert!(s.services_in(Slot::Task).reading());
    assert!(s.services_in(Slot::Task).ports().next().is_some());

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(3.0);
    let tree = rt.a11y_json();
    assert!(tree.contains("Finding ports…"), "no loading state while the services read is in flight");
    assert!(!tree.contains("Other ports"), "ports listed before their services arrived");
    assert!(rt.find("reconnect-ports").is_none());

    rt.state.jobs.set_inline(true);
    settle_terminal(&mut rt.state);
    rt.invalidate();
    rt.frame(4.0);
    let tree = rt.a11y_json();
    assert!(!tree.contains("Finding ports…"));
    assert!(tree.contains("Development server"));
    assert!(rt.find("port-5173-false/open").is_some());

    // Opening the desktop relists the services for a fresh key. The rows on screen stay up
    // while that read is in flight.
    rt.state.jobs.set_inline(false);
    rt.state.open_desktop_in(Slot::Task, child.clone());
    rt.state.tick(5.0);
    assert!(rt.state.services_in(Slot::Task).reading());
    assert!(rt.state.services_in(Slot::Task).desktop_access().is_none(), "the relist forgot the old key");
    rt.invalidate();
    rt.frame(5.0);
    let tree = rt.a11y_json();
    assert!(!tree.contains("Finding ports…"), "a relist flashed the loading state");
    assert!(rt.find("port-5173-false/open").is_some());
}

#[test]
fn archive_moves_a_box_to_the_archived_filter_and_pins_the_selection() {
    let mut s = demo();
    s.select(r("demo-api"));
    s.archive_via_sheet(&[r("demo-api")]);
    for _ in 0..3 {
        s.tick(1.0);
    }
    assert!(!s.visible_boxes().iter().any(|(_, b)| b.id == "demo-api"));
    // Still selected, so it's pinned above the list.
    assert!(matches!(s.sidebar_rows()[0], SidebarRow::Section("Current box")));
    s.sidebar.set_filter(ActivityFilter::Archived);
    assert!(s.visible_boxes().iter().any(|(_, b)| b.id == "demo-api"));
    assert!(s.notice.is_none() || s.notice.as_ref().is_some_and(|n| !n.1), "the sheet archived it without error");
}

#[test]
fn an_archive_asked_for_by_name_opens_its_sheet_and_sends_nothing() {
    let mut s = demo();
    s.box_action(&r("demo-ui"), "archive", None);
    assert!(s.boxes.pending().is_empty(), "no request without the sheet's button");
    assert!(s.action_sheet().is_some_and(|a| a.action == crate::features::boxes::Action::Archive));
}
