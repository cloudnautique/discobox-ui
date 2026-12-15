use super::link::rewrite;
use super::*;
use crate::app::{Msg, State};

#[test]
fn failed_port_poll_preserves_addresses_and_retry_reactivates_them() {
    use crate::app::Host;
    use crate::client::{ClientError, DemoClient};
    let host = Host::new("demo", "Demo", "demo://", true, Arc::new(DemoClient::new(false)));
    let mut state = State::new(vec![host], Default::default());
    state.jobs.set_inline(true);
    state.connect_all();
    for _ in 0..4 {
        state.tick(0.0);
    }
    state.select(BoxRef::new("demo", "demo-ui"));
    state.tick(0.0);
    state.tick(0.0);
    assert!(state.services.workspace.is_available());
    let before: Vec<_> = state.services.workspace.ports().map(Forward::address).collect();
    assert!(!before.is_empty());

    let epoch = state.services.workspace.epoch;
    state.services.workspace.dial_error = Some("earlier tunnel error".into());
    state.apply_services(Slot::Workspace, epoch, Update::Ports(Err(ClientError::new("temporary failure"))), 2.0);
    assert_eq!(state.services.workspace.error(), Some("temporary failure"));
    assert!(!state.services.workspace.is_available());
    assert_eq!(state.services.workspace.ports().map(Forward::address).collect::<Vec<_>>(), before);
    state.tick(6.0);
    state.tick(6.0);
    assert!(state.services.workspace.is_available());
    assert_eq!(state.services.workspace.error(), None);
    assert_eq!(state.services.workspace.ports().map(Forward::address).collect::<Vec<_>>(), before);

    state.select(BoxRef::new("demo", "demo-api"));
    state.tick(6.0);
    assert_eq!(state.services.workspace.ports().count(), 0);
    state.select(BoxRef::new("demo", "demo-ui"));
    state.tick(6.0);
    assert_eq!(state.services.workspace.ports().map(Forward::address).collect::<Vec<_>>(), before);
}

#[test]
fn reconnect_with_no_selection_ignores_an_in_flight_ports_reply() {
    let mut state = State::new(vec![crate::hosts::demo()], Default::default());
    state.jobs.set_inline(true);
    state.connect_all();
    for _ in 0..4 {
        state.tick(0.0);
    }
    state.select(BoxRef::new("demo", "demo-ui"));
    state.tick(0.0);
    assert!(state.services.workspace.identity.is_some());
    let old_epoch = state.services.workspace.epoch;

    state.selection.deselect();
    state.reconnect_ports();
    assert_ne!(state.services.workspace.epoch, old_epoch);
    state.apply_services(Slot::Workspace, old_epoch, Update::Ports(Ok(Vec::new())), 1.0);
    assert!(state.services.workspace.identity.is_none());
    assert!(!state.services.workspace.is_available());
    assert!(state.ports_wake().is_none());
}

#[test]
fn manual_refresh_queues_one_more_ports_read_while_a_read_is_in_flight() {
    for manual in [true, false] {
        let mut state = State::new(vec![crate::hosts::demo()], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..4 {
            state.tick(0.0);
        }
        state.select(BoxRef::new("demo", "demo-ui"));
        state.tick(0.0);
        state.tick(0.0);
        state.prefs.discobox_refresh_policy.manual = manual;
        state.prefs.discobox_refresh_policy.pause_details = !manual;

        state.request_ports();
        state.tick_services(0.0);
        let first = state.jobs.drain();
        assert!(state.services.workspace.ports_reading);
        state.refresh_services_in(Slot::Workspace);
        state.refresh_services_in(Slot::Workspace);
        assert_eq!(state.ports_wake(), None);
        for msg in first {
            state.apply(msg, 0.0);
        }
        assert_eq!(state.ports_wake(), Some(0.0));
        state.tick_services(0.0);
        let second = state.jobs.drain();
        let port_replies =
            second.iter().filter(|msg| matches!(msg, Msg::Services { update: Update::Ports(_), .. })).count();
        assert_eq!(port_replies, 1);
        for msg in second {
            state.apply(msg, 0.0);
        }
        assert_eq!(state.ports_wake(), None);
    }
}

#[test]
fn ports_obey_policy_and_presence_and_only_publish_changes() {
    use crate::app::Host;
    use crate::client::{ClientError, DemoClient};
    let host = Host::new("demo", "Demo", "demo://", true, Arc::new(DemoClient::new(false)));
    let mut state = State::new(vec![host], Default::default());
    state.jobs.set_inline(true);
    state.connect_all();
    for _ in 0..4 {
        state.tick(0.0);
    }
    state.select(BoxRef::new("demo", "demo-ui"));
    state.tick(0.0);
    state.tick(0.0);
    let epoch = state.services.workspace.epoch;
    let ports: Vec<_> = state.services.workspace.ports().map(|p| p.report.clone()).collect();
    assert!(!ports.is_empty());
    assert_eq!(state.ports_wake(), Some(2.0));
    state.set_window_focus(false);
    assert_eq!(state.ports_wake(), Some(10.0));
    state.set_window_visible(false);
    assert_eq!(state.ports_wake(), Some(30.0));
    state.set_window_visible(true);
    state.set_window_focus(true);

    for manual in [false, true] {
        state.prefs.discobox_refresh_policy.manual = manual;
        state.prefs.discobox_refresh_policy.pause_details = !manual;
        assert_eq!(state.ports_wake(), None);
        state.request_ports();
        assert_eq!(state.ports_wake(), Some(state.now));
        state.services.workspace.ports_requested = false;
    }
    state.prefs.discobox_refresh_policy.manual = false;
    assert!(!state.apply(
        Msg::Services { slot: Slot::Workspace, epoch, update: Update::Ports(Ok(ports.into_iter().rev().collect())) },
        1.0
    ));
    let error = || Update::Ports(Err(ClientError::new("temporary failure")));
    assert!(state.apply_services(Slot::Workspace, epoch, error(), 2.0));
    assert_eq!(state.ports_wake(), Some(6.0));
    assert!(!state.apply_services(Slot::Workspace, epoch, error(), 6.0));
    assert_eq!(state.ports_wake(), Some(14.0));
    assert!(state.apply_services(Slot::Workspace, epoch, Update::Ports(Ok(vec![])), 14.0));
    assert_eq!(state.ports_wake(), Some(16.0));
    state.set_window_visible(false);
    assert_eq!(state.ports_wake(), None);
}

#[test]
fn unresolved_localhost_link_waits_for_discovery_or_deadline() {
    let mut state = State::new(Vec::new(), Default::default());
    let url = Url::parse("http://localhost:8080").unwrap();
    state.services.workspace.pending_link = Some((url, 10.0));
    state.services.workspace.finding = true;
    assert!(!state.services.finish_terminal_link(false, 9.9));
    assert!(state.services.workspace.link_missing.is_none());
    assert!(state.services.finish_terminal_link(false, 10.0));
    assert!(state.services.workspace.link_missing.is_some());
    assert!(state.services.workspace.take_open_link().is_none());
}

#[test]
fn the_listing_reports_the_desktops_access_key() {
    let decode = |json| serde_json::from_value::<ServiceList>(json).unwrap().services;
    let mut session = Session {
        rows: decode(serde_json::json!({"services": [
            {"id": "web", "name": "Web", "status": "running", "accessToken": "not-the-desktop"},
            {"id": "ai.discobox.desktop", "name": "Desktop", "status": "stopped", "accessToken": "k3y"},
        ]})),
        ..Session::default()
    };
    assert_eq!(session.desktop_access(), None, "a listing that hasn't answered has no key yet");
    session.listed = true;
    assert_eq!(session.desktop_access(), Some(Some("k3y")));
    // An agent from before the key reports none: the desktop opens without one.
    session.rows = decode(serde_json::json!({"services": [
        {"id": "ai.discobox.desktop", "name": "Desktop", "status": "stopped"},
    ]}));
    assert_eq!(session.desktop_access(), Some(None));
}

#[test]
fn localhost_links_preserve_paths_and_require_a_tcp_forward() {
    let report: ReportedPort = serde_json::from_value(serde_json::json!({"port":5173,"protocol":"http"})).unwrap();
    let forward = Forward { report, local: 61909, _listener: None, binding: (Slot::Workspace, 0) };
    for host in ["localhost", "127.0.0.2", "[::1]", "0.0.0.0"] {
        let url = Url::parse(&format!("https://{host}:5173/a%2Fb?x=1#test")).unwrap();
        assert_eq!(rewrite(url, [&forward].into_iter()).unwrap().as_str(), "https://127.0.0.1:61909/a%2Fb?x=1#test");
    }
    let unmapped = Url::parse("http://localhost:7000").unwrap();
    assert!(rewrite(unmapped, [&forward].into_iter()).is_none());
    let direct = Url::parse("https://example.com:5173").unwrap();
    assert_eq!(rewrite(direct.clone(), std::iter::empty()), Some(direct));
    let udp = Forward { report: ReportedPort { protocol: "udp".into(), ..forward.report }, ..forward };
    assert!(rewrite(Url::parse("http://localhost:5173").unwrap(), [&udp].into_iter()).is_none());
}
