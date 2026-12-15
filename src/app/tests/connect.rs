use super::*;
use crate::client::ErrorKind;

#[test]
fn show_boxes_from_settings_scopes_the_workspace_and_requests_a_single_window_handoff() {
    let mut s = connected(vec![demo_host("local", "This Computer"), demo_host("lab", "Lab")], Prefs::default());
    s.select(r("demo-ui"));
    s.show_boxes_from_settings("lab");
    assert_eq!(s.prefs.scope.as_deref(), Some("lab"));
    assert!(s.selection.selected().is_none_or(|selected| selected.host == "lab"));
    assert!(s.host("local").unwrap().connection().is_connected());
    assert!(s.take_settings_boxes_ready());
    assert!(!s.take_settings_boxes_ready());

    s.show_boxes_from_settings("lab");
    assert!(s.take_settings_boxes_ready(), "Show Boxes still closes Settings when already scoped");
}

#[test]
fn settings_connect_shows_boxes_only_after_the_inventory_loads() {
    let mut s = demo();
    s.disconnect("local");
    s.connect_from_settings("local");
    s.tick(0.0);
    assert!(s.host("local").unwrap().connection().is_connected());
    assert!(!s.take_settings_boxes_ready());
    assert!(s.prefs.scope.is_none());

    s.tick(0.0);
    assert_eq!(s.prefs.scope.as_deref(), Some("local"));
    assert!(s.take_settings_boxes_ready());
    assert!(!s.take_settings_boxes_ready());
}

#[test]
fn saving_a_new_settings_computer_opens_its_boxes_after_it_connects() {
    for show_boxes_for in [Some("lab"), None] {
        let mut s = demo();
        s.sync_hosts(vec![demo_host("local", "This Computer"), demo_host("lab", "Lab")], show_boxes_for);
        for _ in 0..4 {
            s.tick(0.0);
        }
        assert!(s.host("lab").unwrap().connection().is_connected());
        assert_eq!(s.prefs.scope.as_deref(), show_boxes_for);
        assert_eq!(s.take_settings_boxes_ready(), show_boxes_for.is_some());
    }
}

#[test]
fn saving_a_computer_supersedes_its_automatic_recovery() {
    let mut s = demo();
    *s.hosts[0].connection_mut() = Connection::Recovering { error: "offline".into(), retry_at: 0.0 };
    let mut saved = demo_host("local", "This Computer");
    *saved.config_mut() = "updated connection".into();
    s.sync_hosts(vec![saved], Some("local"));
    for _ in 0..4 {
        s.tick(0.0);
    }

    assert!(s.host("local").unwrap().connection().is_connected());
    assert_eq!(s.prefs.scope.as_deref(), Some("local"));
    assert!(s.take_settings_boxes_ready());
}

/// Features asking for each other forever stop at the depth limit, in order, and the app goes on.
#[test]
fn effects_that_ask_for_themselves_stop_at_the_depth_limit() {
    let mut s = demo();
    {
        let mut cx = crate::cx!(s);
        cx.emit(crate::cx::Effect::Cycle);
    }
    s.settle();
    assert_eq!(s.cycles_applied, crate::cx::DEPTH_LIMIT);
    assert_eq!(s.effect_depth, 0);
    assert!(s.effects.next().is_none());
}

/// A handler that settles (as the glue methods it calls do) must not restart the depth count.
#[test]
fn effects_that_settle_inside_a_handler_still_stop_at_the_depth_limit() {
    let mut s = demo();
    {
        let mut cx = crate::cx!(s);
        cx.emit(crate::cx::Effect::NestedCycle);
    }
    s.settle();
    assert_eq!(s.cycles_applied, crate::cx::DEPTH_LIMIT);
    assert_eq!(s.effect_depth, 0);
    assert!(s.effects.next().is_none());
    assert!(!s.settling);
}

#[test]
fn a_feature_changing_prefs_through_its_cx_gets_them_saved_and_effects_run_in_order() {
    let mut s = demo();
    s.selection.deselect();
    let before = s.prefs.confirm_shell_close;
    {
        let mut cx = crate::cx!(s);
        cx.patch_prefs(|p| p.confirm_shell_close = !before);
        cx.emit(crate::cx::Effect::SelectBox(BoxRef::new("local", "demo-ui")));
        cx.emit(crate::cx::Effect::SelectBox(BoxRef::new("local", "demo-api")));
    }
    s.settle();
    assert_eq!(s.prefs.confirm_shell_close, !before);
    assert!(s.save_at.is_some(), "the change is scheduled to be saved");
    assert_eq!(
        s.selection.selected().cloned(),
        Some(BoxRef::new("local", "demo-api")),
        "the later request was applied last"
    );
}

/// One place drops every answer for a connection that has been replaced, whichever feature
/// asked for it.
#[test]
fn an_answer_for_a_replaced_connection_is_dropped_by_the_dispatcher() {
    let mut s = demo();
    let generation = s.host("local").unwrap().generation();
    let before = s.host("local").unwrap().boxes().len();
    assert!(before > 0);
    s.apply(Msg::Host(Scope::new("local", generation + 1), HostMsg::Boxes(Ok(Vec::new()))), 1.0);
    assert_eq!(s.host("local").unwrap().boxes().len(), before, "a newer connection's answer isn't ours yet");
    s.apply(Msg::Host(Scope::new("gone", generation), HostMsg::Boxes(Ok(Vec::new()))), 1.0);
    s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Boxes(Ok(Vec::new()))), 1.0);
    assert_eq!(s.host("local").unwrap().boxes().len(), 0, "the current one lands");
    s.apply(Msg::Host(Scope::new("local", generation + 1), HostMsg::HomeSecrets(Vec::new())), 1.0);
    assert!(!s.home.credentials("local").is_some());
    s.apply(Msg::Host(Scope::new("local", generation), HostMsg::HomeSecrets(Vec::new())), 1.0);
    assert!(s.home.credentials("local").is_some());
}

#[test]
fn a_failed_settings_connect_never_hands_off_on_retry_or_recovery() {
    for automatic in [false, true] {
        let mut s = demo();
        s.disconnect("local");
        s.connect_from_settings("local");
        let generation = s.host("local").unwrap().generation();
        s.apply(
            Msg::Host(
                Scope::new("local", generation),
                HostMsg::Project(Err(ClientError::new("offline").kind(ErrorKind::Transport))),
            ),
            0.0,
        );
        s.retry_host("local", automatic);
        for _ in 0..4 {
            s.tick(0.0);
        }
        assert!(s.host("local").unwrap().connection().is_connected());
        assert!(s.prefs.scope.is_none());
        assert!(!s.take_settings_boxes_ready());
    }
}

#[test]
fn disconnecting_cancels_the_settings_handoff_for_an_in_flight_connect() {
    let mut s = demo();
    s.disconnect("local");
    s.connect_from_settings("local");
    s.tick(0.0);
    s.disconnect("local");
    s.tick(0.0);
    assert!(s.prefs.scope.is_none());
    assert!(!s.take_settings_boxes_ready());
}

#[test]
fn changing_computers_clears_secrets_and_drops_a_stale_catalog() {
    let mut s = connected(vec![demo_host("local", "This Computer"), demo_host("lab", "Lab")], Prefs::default());
    s.open_new_box();
    let d = s.new_box.as_mut().unwrap();
    d.repository = TextEdit::new("example/project");
    d.add_secret();
    d.secrets[0].token = TextEdit::new("fixture-token");
    s.choose_new_box_host("lab");
    let mut answers = s.jobs.drain();
    let current = answers.pop().unwrap();
    s.apply(current, 0.0);
    s.new_box.as_mut().unwrap().pool = "remote".into();
    for answer in answers {
        s.apply(answer, 0.0);
    }
    let d = s.new_box.as_ref().unwrap();
    assert_eq!(d.host, "lab");
    assert_eq!(d.pool, "remote");
    assert_eq!(d.repository.text, "example/project");
    assert!(d.secrets.is_empty());
}

#[test]
fn settings_notice_is_visible_without_a_selected_box() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    std::fs::write(&path, b"{").unwrap();
    let mut s = State::new(Vec::new(), Prefs::default());
    s.notice = Some((Prefs::load_from(&path).unwrap_err(), true));

    let mut rt = rune::Runtime::new(s, crate::ui::view, (1320.0, 850.0), rune::Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.find("notice-dismiss").is_some());
}

#[test]
fn opening_the_last_lead_saves_the_closed_inspector() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    let mut s = demo();
    let lead = r("demo-ui");
    s.select(lead.clone());
    s.prefs_path = Some(path.clone());
    s.flush_prefs();
    assert!(Prefs::load_from(&path).unwrap().inspector_open);

    s.open_lead(lead);
    s.tick(SAVE_DELAY);
    assert!(!Prefs::load_from(&path).unwrap().inspector_open);
}

#[test]
fn quit_and_window_close_flush_pending_settings_before_the_debounce() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    let mut s = demo();
    s.prefs_path = Some(path.clone());

    crate::flush_prefs_on_exit(&mut s, &mut rune::Tx::default());
    assert!(!path.exists());
    s.set_grouping(Grouping::Parent);
    assert!(s.save_at.unwrap() > s.now);

    crate::flush_prefs_on_exit(&mut s, &mut rune::Tx::default());
    assert_eq!(Prefs::load_from(&path).unwrap().box_grouping, Grouping::Parent);
    assert!(s.save_at.is_none());

    // If Rune runs both hooks, the second flush must leave the saved file alone.
    let original = std::fs::read_to_string(&path).unwrap();
    let with_whitespace = format!("{original}\n");
    std::fs::write(&path, &with_whitespace).unwrap();
    crate::flush_prefs_on_exit(&mut s, &mut rune::Tx::default());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), with_whitespace);
}

#[test]
fn connecting_lists_boxes_and_selects_the_first() {
    let s = demo();
    assert!(s.hosts[0].connection().is_connected());
    assert_eq!(s.hosts[0].boxes().len(), 6);
    assert!(s.selection.selected().is_some());
}

#[test]
fn events_update_the_inbox_and_newer_state_survives_an_in_flight_listing() {
    use crate::activity::ActivityState;
    use crate::client::events::Update;

    let mut s = demo();
    let generation = s.hosts[0].generation();
    let send =
        |s: &mut State, update| s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Events(update)), 2.0);
    let rows = s.hosts[0].boxes().to_vec();
    let original_title = s.find_box(&r("demo-ui")).unwrap().display_name.clone();

    s.refresh_host("local");
    let event = serde_json::from_value(serde_json::json!({
        "projectId": "demo", "sandboxId": "demo-ui", "name": "demo-ui",
        "state": "ready", "displayState": "running",
        "program": { "state": "blocked", "kind": "question" }
    }))
    .unwrap();
    send(&mut s, Update::Replace([("demo-ui".into(), event)].into()));
    send(&mut s, Update::Delete("demo-api".into()));
    assert_eq!(s.inventory_interval("local"), Some(15.0));

    s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Boxes(Ok(rows.clone()))), 3.0);
    assert_eq!(s.hosts[0].boxes().len(), 1);
    let row = s.find_box(&r("demo-ui")).unwrap();
    assert_eq!(row.display_name, original_title);
    assert_eq!(s.approvals.box_activity("local", row, true, crate::activity::now()).state, ActivityState::Question);

    send(&mut s, Update::Offline);
    assert_eq!(s.inventory_interval("local"), Some(3.0));
    s.refresh_host("local");
    s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Boxes(Ok(rows))), 4.0);
    assert_eq!(s.hosts[0].boxes().len(), 6);

    s.disconnect("local");
    send(&mut s, Update::Delete("demo-ui".into()));
    assert_eq!(s.hosts[0].boxes().len(), 6);
}

#[test]
fn read_counts_track_scheduled_jobs_and_retired_results() {
    let mut s = demo();
    assert_eq!(s.hosts[0].reads(), Default::default());
    s.refresh();
    s.tick(1.0);
    assert_eq!(s.hosts[0].reads().finished, 0);
    s.read_inventory("local", true);
    assert_eq!(s.hosts[0].reads().in_flight, 1);
    s.tick(2.0);
    assert_eq!(s.hosts[0].reads().finished, 1);
    s.read_inventory("local", true);
    s.disconnect("local");
    s.tick(2.0);
    let reads = s.hosts[0].reads();
    assert_eq!((reads.in_flight, reads.finished, reads.cancelled), (0, 1, 1));
}

#[test]
fn two_hosts_list_together_and_scope_narrows() {
    let mut s = connected(vec![demo_host("a", "Studio"), demo_host("b", "Lab")], Prefs::default());
    assert_eq!(s.visible_boxes().len(), 12);
    s.set_scope(Some("b".into()));
    assert!(s.visible_boxes().iter().all(|(h, _)| h.id() == "b"));
    assert_eq!(s.selection.selected().unwrap().host, "b");
    // The computer's name narrows a search across all computers.
    s.set_scope(None);
    *s.sidebar.search_mut() = TextEdit::new("lab");
    assert_eq!(s.visible_boxes().len(), 6);
    assert!(s.visible_boxes().iter().all(|(h, _)| h.id() == "b"));
    *s.sidebar.search_mut() = TextEdit::new("lab pagination");
    assert_eq!(s.visible_boxes().len(), 1);
}

#[test]
fn cadence_follows_presence_and_the_active_host() {
    let mut s = State::new(vec![demo_host("a", "A"), demo_host("b", "B")], Prefs::default());
    assert_eq!(s.inventory_interval("a"), Some(3.0));
    assert_eq!(s.inventory_interval("b"), Some(10.0));
    s.set_presence(Presence::Visible);
    assert_eq!(s.inventory_interval("a"), Some(15.0));
    s.set_presence(Presence::Hidden);
    assert_eq!(s.inventory_interval("b"), Some(60.0));
    s.prefs.discobox_refresh_policy.manual = true;
    assert_eq!(s.inventory_interval("a"), None);
}

#[test]
fn transport_failure_backs_off_with_jitter_and_keeps_the_boxes() {
    use std::sync::atomic::{AtomicBool, Ordering};
    struct Flaky(AtomicBool);
    impl crate::client::Client for Flaky {
        fn perform(&self, req: &Request) -> crate::client::Result<Vec<u8>> {
            if self.0.load(Ordering::SeqCst) {
                return Err(ClientError::new("dial: refused").kind(ErrorKind::Transport));
            }
            DemoClient::new(false).perform(req)
        }
    }
    let flaky = Arc::new(Flaky(false.into()));
    let mut s = connected(vec![Host::new("l", "L", "x", true, flaky.clone())], Prefs::default());
    assert_eq!(s.hosts[0].boxes().len(), 6);
    flaky.0.store(true, Ordering::SeqCst);
    s.tick(10.0);
    s.tick(10.0);
    let &Connection::Recovering { retry_at, .. } = s.hosts[0].connection() else {
        panic!("{:?}", s.hosts[0].connection())
    };
    assert!((10.0 + 2.0 * 0.85..=10.0 + 2.0 * 1.15).contains(&retry_at));
    assert_eq!(s.hosts[0].boxes().len(), 6, "last-known boxes stay");
    assert_eq!(s.troubled_hosts().len(), 1);
    s.tick(retry_at);
    s.tick(retry_at);
    let &Connection::Recovering { retry_at: next, .. } = s.hosts[0].connection() else { panic!() };
    assert!((retry_at + 4.0 * 0.85..=retry_at + 4.0 * 1.15).contains(&next));
    flaky.0.store(false, Ordering::SeqCst);
    s.retry("l");
    s.tick(next);
    s.tick(next);
    assert!(s.hosts[0].connection().is_connected());
}

#[test]
fn network_hint_retires_the_interrupted_transport_and_resubscribes_to_events() {
    use crate::client::events::{Publish, Update};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

    #[derive(Default)]
    struct Interrupted {
        stale: AtomicBool,
        reads: AtomicUsize,
        retires: AtomicUsize,
        streams: AtomicUsize,
    }

    impl crate::client::Client for Interrupted {
        fn perform(&self, req: &Request) -> crate::client::Result<Vec<u8>> {
            if matches!(req.operation, Operation::DefaultProject | Operation::Sandboxes) {
                self.reads.fetch_add(1, SeqCst);
                if self.stale.load(SeqCst) {
                    return Err(ClientError::new("stale path").kind(ErrorKind::Transport));
                }
            }
            DemoClient::new(false).perform(req)
        }

        fn retire_transport(&self) {
            self.stale.store(false, SeqCst);
            self.retires.fetch_add(1, SeqCst);
        }

        fn project_events(self: Arc<Self>, _: String, _: Publish) -> Option<crate::client::EventTask> {
            self.streams.fetch_add(1, SeqCst);
            Some(Box::pin(std::future::pending()))
        }
    }

    let interrupted = Arc::new(Interrupted::default());
    let untouched = Arc::new(Interrupted::default());
    let mut s = connected(vec![Host::new("sleeping", "Sleeping", "x", false, interrupted.clone())], Prefs::default());
    let generation = s.host("sleeping").unwrap().generation();
    assert_eq!(interrupted.streams.load(SeqCst), 1);
    s.hosts.add(Host::new("disconnected", "Disconnected", "x", false, untouched.clone()));
    s.disconnect("disconnected");
    interrupted.stale.store(true, SeqCst);
    s.refresh();
    s.tick(1.0);
    s.connection_hint();
    s.connection_hint();
    assert_eq!(interrupted.retires.load(SeqCst), 1);
    s.tick(1.1);
    s.tick(1.1);
    assert!(s.host("sleeping").unwrap().connection().is_connected());
    assert_eq!(interrupted.streams.load(SeqCst), 2);
    assert_eq!(untouched.reads.load(SeqCst), 0);
    s.apply(Msg::Host(Scope::new("sleeping", generation), HostMsg::Events(Update::Replace(Default::default()))), 1.1);
    assert_eq!(s.host("sleeping").unwrap().boxes().len(), 6);
    let reads = interrupted.reads.load(SeqCst);
    s.connection_hint();
    s.connection_hint();
    assert_eq!(interrupted.reads.load(SeqCst), reads + 1);
}

#[test]
fn refused_connection_needs_action() {
    struct Refused;
    impl crate::client::Client for Refused {
        fn perform(&self, _: &Request) -> crate::client::Result<Vec<u8>> {
            Err(ClientError::new("certificate").kind(ErrorKind::Certificate))
        }
    }
    let s = connected(vec![Host::new("l", "L", "x", false, Arc::new(Refused))], Prefs::default());
    assert_eq!(s.hosts[0].connection().badge(false), "Connection issue");
    assert_eq!(s.next_wake(), None);
}

#[test]
fn a_failed_connection_says_which_step_failed_the_route_tried_and_the_error() {
    use crate::net::diagnosis::Step;
    struct Failing(ClientError);
    impl crate::client::Client for Failing {
        fn perform(&self, _: &Request) -> crate::client::Result<Vec<u8>> {
            Err(self.0.clone())
        }
    }
    let cases = [
        (ClientError::new("the store is locked").step(Step::KeyRead), "Key store: reading the key"),
        (ClientError::new("not kept").step(Step::KeyCreate), "Key store: creating the key"),
        (ClientError::new("bad pem").step(Step::KeyImport), "Key store: importing the CLI key"),
        (ClientError::new("no route").kind(ErrorKind::Transport), "Route: reaching the server"),
        (ClientError::new("untrusted").kind(ErrorKind::Certificate), "Route: reaching the server"),
        (ClientError::new("not enrolled").step(Step::Enrollment), "Enrollment or sign-in"),
        (
            ClientError { http_status: Some(403), ..ClientError::new("no").kind(ErrorKind::Unauthorized) },
            "The server refused the request",
        ),
    ];
    for (error, step) in cases {
        let message = error.message.clone();
        let s = connected(
            vec![Host::new("l", "L", "https://lab.example.com", false, Arc::new(Failing(error)))],
            Prefs::default(),
        );
        let text = s.hosts[0].diagnosis().expect("a failed connection has a diagnosis");
        assert!(text.contains(&format!("Step that failed: {step}")), "{step}: {text}");
        assert!(text.contains("Route tried: HTTPS https://lab.example.com"), "{text}");
        assert!(text.contains(&format!("Error: {message}")), "{text}");
    }
    let healthy = demo();
    assert_eq!(healthy.hosts[0].diagnosis(), None, "a connected computer has nothing to diagnose");
}

#[test]
fn selection_is_remembered_per_computer() {
    let mut s = demo();
    s.select(r("demo-api"));
    let t = connected(vec![demo_host("local", "This Computer")], s.prefs.clone());
    assert_eq!(t.selection.selected().cloned(), Some(r("demo-api")));
}

/// A client that answers nothing, standing for a real server that isn't there (not the demo).
struct Silent;

impl crate::client::Client for Silent {
    fn perform(&self, _: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
        Err(ClientError::new("silent"))
    }
}

fn silent_host(id: &str) -> Host {
    Host::new(id, id, format!("https://{id}.example"), false, std::sync::Arc::new(Silent))
}

/// sec:t35. A computer removed and added again under the same id is a new connection: its
/// generation continues above the old one, so an answer meant for the earlier one is not current.
#[test]
fn a_computer_added_again_does_not_restart_its_generation() {
    let mut s = demo();
    s.sync_hosts(vec![demo_host("local", "This Computer"), silent_host("lab")], None);
    let before = s.host("lab").unwrap().generation();
    assert!(before >= 1, "connecting counted once");
    s.sync_hosts(vec![demo_host("local", "This Computer")], None);
    assert!(s.host("lab").is_none(), "removed");
    s.sync_hosts(vec![demo_host("local", "This Computer"), silent_host("lab")], None);
    let after = s.host("lab").unwrap().generation();
    assert!(after > before, "an old answer (generation {before}) must not pass as current ({after})");
    assert!(!s.hosts.is_current("lab", before));
}

#[test]
fn the_dispatcher_alone_drops_an_answer_for_a_replaced_connection_and_lets_the_recorded_kinds_through() {
    let mut s = demo();
    let generation = s.host("local").unwrap().generation();
    let delivered = |generation| Msg::SourceDelivered {
        target: BoxRef::new("local", "demo-ui"),
        generation,
        result: Err(crate::client::ClientError::new("late")),
    };
    // A delivery the server took is noted whichever connection brings the answer (rule 1).
    assert_eq!(delivered(generation).asked_of(), None);
    assert!(s.apply(delivered(generation + 1), 0.0));
    assert!(!s.source_deliveries.is_empty(), "a feature saw it");
    s.source_deliveries.clear();
    // What is read for display only, from a connection that has been replaced, is dropped before
    // any feature sees it.
    let read = |generation| {
        Msg::NewBox(crate::features::new_box::Update::Catalog {
            ticket: 0,
            host: "local".into(),
            generation,
            result: Err(crate::client::ClientError::new("late")),
        })
    };
    assert_eq!(read(generation).asked_of(), Some(("local", generation)));
    assert!(!s.apply(read(generation + 1), 0.0));
    assert!(!s.apply(read(generation.wrapping_sub(1)), 0.0));

    // What reports a change the server already made names no connection, so the feature records it.
    let done = Msg::Boxes(Box::new(crate::features::boxes::BoxesMsg::Done {
        target: BoxRef::new("local", "demo-ui"),
        generation: generation + 7,
        action: "start".into(),
        sheet: None,
        result: Ok(()),
    }));
    assert_eq!(done.asked_of(), None);
    assert!(s.apply(done, 0.0));
}
