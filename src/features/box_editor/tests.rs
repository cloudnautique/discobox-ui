use super::link::{address_key, parse_link};
use super::*;
use crate::app::{Connection, State};

#[test]
fn link_parser_accepts_local_and_remote_and_rejects_credentials_or_nested_paths() {
    assert!(parse_link("discobox:///sbx_local").unwrap().server.is_none());
    let remote = parse_link("discobox+https://example.test:443/sbx_remote").unwrap();
    assert_eq!(address_key(remote.server.unwrap()), "https://example.test");
    for raw in [
        "discobox://user:token@example.test/sbx_x",
        "discobox:///sbx_x/elsewhere",
        "discobox:///%2Fetc",
        "discobox:///sbx_x?addr=127.0.0.1:5",
        "https://example.test/sbx_x",
    ] {
        assert!(parse_link(raw).is_err(), "{raw}");
    }
}

fn editor_fixture() -> State {
    use crate::app::Host;
    use crate::client::{Client, Request, Result};
    use std::sync::Arc;

    struct Fixture;
    impl Client for Fixture {
        fn perform(&self, _: &Request) -> Result<Vec<u8>> {
            panic!("editor discovery must not contact a server");
        }
    }

    let mut host = Host::new("fixture", "Fixture", "https://fixture.invalid", false, Arc::new(Fixture));
    *host.connection_mut() = Connection::Connected;
    *host.project_id_mut() = Some("project".into());
    *host.editor_server_mut() = Some(editor::Server {
        address: host.address().to_owned(),
        remote: false,
        relays: String::new(),
        direct_only: false,
    });
    host.boxes_mut().push(
        serde_json::from_value(serde_json::json!({
            "id": "box",
            "displayName": "Fixture box",
            "runtime": {"displayState":"running","state":"ready","runtimeState":"running"},
        }))
        .unwrap(),
    );
    let mut state = State::new(vec![host], crate::prefs::Prefs::classic());
    state.jobs.set_inline(true);
    state.selection.set_for_test(Some(BoxRef::new("fixture", "box")));
    state
}

#[test]
fn editor_open_waits_for_the_first_snapshot() {
    use rune::{Env, Runtime};

    let mut rt = Runtime::new(editor_fixture(), crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.accessibility_json().to_string().contains("Looking for editors…"));

    rt.state.begin_editor(Editor::Zed);
    assert!(rt.state.editor.intent.is_none());
    let id = rt.state.editor.discovery_id;
    let launcher = PathBuf::from("/fixture/zed");
    assert!(!discover(&mut rt.state, id.wrapping_sub(1), Vec::new(), None));
    assert!(discover(&mut rt.state, id, vec![(Editor::Zed, launcher.clone())], None));
    let intent = rt.state.editor.intent.as_ref().unwrap();
    assert_eq!(intent.target, BoxRef::new("fixture", "box"));
    assert_eq!(intent.launcher, launcher);
    assert!(matches!(intent.stage, Stage::Locate));
    rt.invalidate();
    rt.frame(0.0);
    assert!(!rt.accessibility_json().to_string().contains("Looking for editors…"));
}

#[test]
fn an_empty_first_snapshot_finishes_loading_and_reports_the_missing_editor() {
    let mut state = editor_fixture();
    state.begin_editor(Editor::Zed);
    let id = state.editor.discovery_id;
    assert!(discover(&mut state, id, Vec::new(), None));
    assert!(!state.editor.looking_for_editors());
    assert!(state.editor.pending_open.is_none());
    assert!(state.editor.intent.is_none());
    assert!(state.notice.as_ref().is_some_and(|(message, error)| *error && message.contains("Zed was not found")));
}

#[test]
fn queued_open_is_discarded_if_the_selected_box_changes() {
    let mut state = editor_fixture();
    state.begin_editor(Editor::Zed);
    state.selection.deselect();
    let id = state.editor.discovery_id;
    discover(&mut state, id, vec![(Editor::Zed, "/fixture/zed".into())], None);
    assert!(state.editor.intent.is_none());
    assert!(state.editor.pending_open.is_none());
}

#[test]
fn editor_discovery_uses_the_latest_worker_snapshot() {
    let mut state = State::new(Vec::new(), crate::prefs::Prefs::classic());
    state.jobs.set_inline(true);
    state.discover_editors(true);
    let first = state.editor.discovery_id;
    state.prefs.editor_apps.insert(Editor::Zed.id().into(), "/configured/Zed".into());
    state.prefs_changed();
    let latest = state.editor.discovery_id;
    assert_ne!(first, latest);
    assert!(discover(&mut state, latest, vec![(Editor::Zed, "/configured/Zed".into())], None));
    let revision = state.editor.revision;
    assert!(!discover(&mut state, first, Vec::new(), None));
    assert_eq!(state.editor.installed, [Editor::Zed]);
    assert_eq!(state.editor.revision, revision);
    state.prefs_changed();
    assert_eq!(state.editor.discovery_id, latest);
}

/// Delivers a discovery answer as the worker would, and says whether the window changed.
fn discover(state: &mut State, id: u64, launchers: Vec<(Editor, PathBuf)>, cli: Option<PathBuf>) -> bool {
    state.apply(crate::app::Msg::Editor(Box::new(Update::Discovered { id, launchers, cli })), 0.0)
}

/// cc2:H3: a launch answered after its computer reconnected closes the sheet and lets go of the
/// box, instead of leaving "Running" that cannot be dismissed.
#[test]
fn a_launch_answered_after_a_reconnect_does_not_stay_running() {
    let mut s = editor_fixture();
    let target = BoxRef::new("fixture", "box");
    let intent = Intent {
        target: target.clone(),
        title: "Fixture box".into(),
        computer: "Fixture".into(),
        editor: Editor::VSCode,
        launcher: PathBuf::new(),
        generation: s.hosts[0].generation(),
        project: "project".into(),
        cli: None,
        stage: Stage::Running,
    };
    s.editor.intent = Some(intent.clone());
    *s.hosts[0].generation_mut() += 1;

    assert!(s.apply(crate::app::Msg::Editor(Box::new(Update::Opened { intent, result: Ok(()) })), 0.0));
    assert!(s.editor.intent.is_none(), "the Running sheet is gone");
}

#[test]
fn a_late_launch_answer_leaves_a_newer_launch_alone() {
    let mut s = editor_fixture();
    let make = |generation, stage| Intent {
        target: BoxRef::new("fixture", "box"),
        title: "Fixture box".into(),
        computer: "Fixture".into(),
        editor: Editor::VSCode,
        launcher: PathBuf::new(),
        generation,
        project: "project".into(),
        cli: None,
        stage,
    };
    let old = make(s.hosts[0].generation(), Stage::Running);
    *s.hosts[0].generation_mut() += 1;
    s.editor.intent = Some(make(s.hosts[0].generation(), Stage::Running));
    assert!(s.apply(crate::app::Msg::Editor(Box::new(Update::Opened { intent: old, result: Ok(()) })), 0.0));
    assert!(s.editor.intent.is_some(), "the launch on the new connection is still running");
}
