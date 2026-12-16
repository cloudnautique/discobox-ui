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

fn fixture_box() -> BoxRef {
    BoxRef::new("fixture", "box")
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
            "displayName": "Fixture task",
            "runtime": {"displayState":"running","state":"ready","runtimeState":"running"},
        }))
        .unwrap(),
    );
    let mut state = State::new(vec![host], crate::prefs::Prefs::default());
    state.jobs.set_inline(true);
    state.selection.set_for_test(Some(BoxRef::new("fixture", "box")));
    state
}

#[test]
fn editor_open_waits_for_the_first_snapshot() {
    let mut state = editor_fixture();
    state.begin_editor(fixture_box(), Editor::Zed);
    assert!(state.editor.looking_for_editors());
    assert!(state.editor.intent.is_none());
    let id = state.editor.discovery_id;
    let launcher = PathBuf::from("/fixture/zed");
    assert!(!discover(&mut state, id.wrapping_sub(1), Vec::new(), None));
    assert!(discover(&mut state, id, vec![(Editor::Zed, launcher.clone())], None));
    let intent = state.editor.intent.as_ref().unwrap();
    assert_eq!(intent.target, BoxRef::new("fixture", "box"));
    assert_eq!(intent.launcher, launcher);
    assert!(matches!(intent.stage, Stage::Locate));
    assert!(!state.editor.looking_for_editors());
}

#[test]
fn an_empty_first_snapshot_finishes_loading_and_reports_the_missing_editor() {
    let mut state = editor_fixture();
    state.begin_editor(fixture_box(), Editor::Zed);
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
    state.begin_editor(fixture_box(), Editor::Zed);
    state.selection.deselect();
    let id = state.editor.discovery_id;
    discover(&mut state, id, vec![(Editor::Zed, "/fixture/zed".into())], None);
    assert!(state.editor.intent.is_none());
    assert!(state.editor.pending_open.is_none());
}

#[test]
fn editor_discovery_uses_the_latest_worker_snapshot() {
    let mut state = State::new(Vec::new(), crate::prefs::Prefs::default());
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
        title: "Fixture task".into(),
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
        title: "Fixture task".into(),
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

/// The box menu opens any box it is for, not only the open one, and a queued open lasts as long as
/// the person stays where they asked.
#[test]
fn a_box_that_is_not_open_can_be_opened_in_an_editor() {
    let mut s = editor_fixture();
    s.selection.deselect();
    s.begin_editor(fixture_box(), Editor::Zed);
    let id = s.editor.discovery_id;
    discover(&mut s, id, vec![(Editor::Zed, "/fixture/zed".into())], None);
    assert_eq!(s.editor.intent.as_ref().map(|i| i.target.clone()), Some(fixture_box()));
}

#[test]
fn only_a_connected_startable_idle_box_opens_in_an_editor() {
    let ready = |change: fn(&mut State)| {
        let mut s = editor_fixture();
        change(&mut s);
        s.can_open_editor(&fixture_box())
    };
    assert!(ready(|_| {}));
    assert!(!ready(|s| *s.hosts[0].connection_mut() = Connection::Connecting));
    assert!(!ready(|s| *s.hosts[0].editor_server_mut() = None));
    assert!(!ready(|s| s.boxes.put_pending(&fixture_box(), "stop")));
    assert!(!ready(|s| s.hosts[0].boxes_mut().clear()));
    let s = editor_fixture();
    assert!(!s.can_open_editor(&BoxRef::new("fixture", "another")));
}

#[test]
fn the_preferred_editor_is_the_last_used_else_the_only_one() {
    let mut e = EditorState::default();
    assert_eq!(e.preferred(Some("zed")), None, "nothing is installed");
    e.demo_installed(&Editor::ALL);
    assert_eq!(e.preferred(None), None, "two, and neither was used");
    assert_eq!(e.preferred(Some("zed")), Some(Editor::Zed));
    e.demo_installed(&[Editor::VSCode]);
    assert_eq!(e.preferred(Some("zed")), Some(Editor::VSCode), "the last one used is gone");
}

/// P3: the confirmations carry what they were drawn for, and any other press does nothing.
#[test]
fn a_confirmation_drawn_for_another_launch_does_nothing() {
    let mut s = editor_fixture();
    let intent = |id: &str, stage| Intent {
        target: BoxRef::new("fixture", id),
        title: "Fixture task".into(),
        computer: "Fixture".into(),
        editor: Editor::VSCode,
        launcher: PathBuf::new(),
        generation: s.hosts[0].generation(),
        project: "project".into(),
        cli: None,
        stage,
    };
    let (shown, other) = (intent("box", Stage::Start), intent("other", Stage::Start));
    let (ssh, zed) = (intent("box", Stage::Ssh), Intent { editor: Editor::Zed, ..shown.clone() });
    assert_ne!(shown.bind(), other.bind());
    assert_ne!(shown.bind(), zed.bind());

    s.editor.intent = Some(shown);
    s.editor_start_and_open(&other.bind());
    assert!(matches!(s.editor.intent.as_ref().unwrap().stage, Stage::Start), "still asking");
    assert!(s.boxes.pending().is_empty());

    s.editor.intent = Some(ssh);
    s.editor_ssh_ready(&other.bind());
    assert!(!s.prefs.editor_ssh_configured);
    assert!(matches!(s.editor.intent.as_ref().unwrap().stage, Stage::Ssh), "still asking");
}

/// A launch that worked is what the header and a linked box offer next; one that failed is not.
#[test]
fn a_launch_that_worked_is_remembered() {
    let mut s = editor_fixture();
    s.editor.demo_installed(&Editor::ALL);
    // A finished launch reads its computer's boxes again: answered in process.
    *s.hosts[0].client_mut() = std::sync::Arc::new(crate::client::DemoClient::new(false).posing_as_computer());
    let answer = |s: &mut State, editor, result| {
        let intent = Intent {
            target: fixture_box(),
            title: "Fixture task".into(),
            computer: "Fixture".into(),
            editor,
            launcher: PathBuf::new(),
            generation: s.hosts[0].generation(),
            project: "project".into(),
            cli: None,
            stage: Stage::Running,
        };
        s.editor.intent = Some(intent.clone());
        s.apply(crate::app::Msg::Editor(Box::new(Update::Opened { intent, result })), 0.0);
        s.editor.preferred(s.prefs.last_box_editor.as_deref())
    };
    assert_eq!(answer(&mut s, Editor::Zed, Err(Stage::Error("no".into()))), None);
    assert_eq!(answer(&mut s, Editor::Zed, Ok(())), Some(Editor::Zed));
    assert_eq!(s.prefs.last_box_editor.as_deref(), Some("zed"));
    assert_eq!(answer(&mut s, Editor::VSCode, Ok(())), Some(Editor::VSCode));
}
