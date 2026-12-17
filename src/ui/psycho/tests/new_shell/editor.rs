use super::*;
use crate::editor::Editor;
use crate::features::box_editor::Stage;

// *Open in editor* and the workspace tools: header B's buttons and the box menu.

/// A box on a computer whose boxes open in an editor (the demo's answers, in process).
fn lab_box(id: &str, installed: &[Editor]) -> State {
    let mut s = State::new(Vec::new(), Prefs::default());
    crate::scenes::editor_scene(&mut s, id, installed);
    s
}

fn at(s: State, width: f32) -> Runtime<State> {
    let mut rt = Runtime::new(s, crate::ui::view, (width, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.1);
    rt
}

fn offers(rt: &Runtime<State>, id: &str) -> bool {
    rt.popup_menu().expect("a menu").find(id).is_some()
}

#[test]
fn scene_header_editor_and_tools() {
    let a11y = at(lab_box("demo-ui", &[Editor::VSCode]), 1700.0).a11y_json();
    says(&a11y, &["VS Code", "Open Native macOS workspace in VS Code", "Editor", "Workspace tools"]);
    // Two editors and neither used yet: only the menu. A stopped box starts first.
    let a11y = at(lab_box("demo-ui", &Editor::ALL), 1700.0).a11y_json();
    never_says(&a11y, &["VS Code", "Zed"]);
    let a11y = at(lab_box("demo-api", &[Editor::Zed]), 1700.0).a11y_json();
    says(&a11y, &["Start and open "]);
    // Before the first discovery answers.
    says(&at(open_box("demo-ui"), 1700.0).a11y_json(), &["Looking for editors\u{2026}"]);
}

#[test]
fn the_editor_menu_lists_the_editors_and_locate() {
    let mut rt = at(lab_box("demo-ui", &[Editor::VSCode]), 1320.0);
    press(&mut rt, "editor-picker");
    let menu = rt.popup_menu().expect("the editor menu");
    assert_eq!(menu.find("editor-vscode").map(|i| i.title()), Some("VS Code"));
    assert!(menu.find("editor-zed").is_none(), "not installed");
    assert!(menu.find("locate-zed").is_some());

    let mut rt = at(lab_box("demo-api", &[Editor::VSCode]), 1320.0);
    press(&mut rt, "editor-picker");
    let menu = rt.popup_menu().expect("the editor menu");
    assert_eq!(menu.find("editor-vscode").map(|i| i.title()), Some("Start & Open in VS Code\u{2026}"));

    let mut rt = at(lab_box("demo-ui", &[]), 1320.0);
    press(&mut rt, "editor-picker");
    assert!(rt.popup_menu().expect("the editor menu").find("no-editors").is_some_and(|i| !i.is_enabled()));
}

/// Picks an item of the tools button's menu.
fn pick_tool(rt: &mut Runtime<State>, id: &str) {
    rt.state.jobs.set_inline(true);
    press(rt, "workspace-tools-menu");
    assert!(offers(rt, "audit") && offers(rt, "tools"));
    rt.resolve_popup(Some(id)).unwrap();
    settle_frames(rt);
}

fn settle_frames(rt: &mut Runtime<State>) {
    for _ in 0..4 {
        let now = rt.state.now + 0.1;
        rt.state.tick(now);
        rt.invalidate();
        rt.frame(now);
    }
}

#[test]
fn the_tools_button_opens_audit_and_tools() {
    let mut rt = at(open_box("demo-ui"), 1320.0);
    pick_tool(&mut rt, "audit");
    says(&rt.a11y_json(), &["Close Audit"]);

    let mut rt = at(open_box("demo-ui"), 1320.0);
    pick_tool(&mut rt, "tools");
    assert!(rt.state.extras.tools.is_some());
    rt.state.launch_tool(Some("ai.discobox.diff"), false);
    settle_frames(&mut rt);
    says(&rt.a11y_json(), &["Hide session"]);
}

/// The pages and panes that draw no terminals: what the tools open must not stay behind them.
fn covered() -> [(&'static str, State); 4] {
    let mut overview = open_box("demo-manager");
    overview.pane_to_summary();
    let mut files = open_box("demo-ui");
    files.toggle_files();
    files.toggle_files_max();
    // A page over an open Files pane.
    let mut behind = open_box("demo-manager");
    behind.show_manager_in_pane(crate::features::shell::ManagerPaneTab::Files);
    behind.set_manager_tab(ManagerTab::Reports);
    [
        ("a task on Activity", open_box("demo-worker-triage")),
        ("a manager on Overview", overview),
        ("maximized Files", files),
        ("a manager on Reports over Files", behind),
    ]
}

#[test]
fn audit_shows_from_every_tab() {
    for (from, s) in covered() {
        assert!(!s.terminals_showing(), "{from}: starts covered");
        let mut rt = at(s, 1320.0);
        pick_tool(&mut rt, "audit");
        says(&rt.a11y_json(), &["Close Audit", "Agent terminal"]);
        assert!(rt.state.terminals_showing(), "{from}");
        assert!(!rt.state.files.visible() || from == "maximized Files", "{from}: Terminal, not Files");
    }
}

#[test]
fn a_tool_session_shows_from_every_tab() {
    for (from, s) in covered() {
        let mut rt = at(s, 1320.0);
        pick_tool(&mut rt, "tools");
        assert!(!rt.state.terminals_showing(), "{from}: the sheet alone moves nothing");
        rt.state.launch_tool(Some("ai.discobox.diff"), false);
        settle_frames(&mut rt);
        says(&rt.a11y_json(), &["Hide session", "Agent terminal"]);
    }
}

/// Audit and a session are read again only while they are drawn, and at once on the way back.
#[test]
fn a_hidden_audit_or_session_is_not_polled() {
    // An answer is applied on the tick after the one that asked.
    fn ticks(s: &mut State, from: f64) {
        s.tick(from);
        s.tick(from + 0.1);
    }
    let mut s = open_box("demo-manager");
    s.open_audit();
    ticks(&mut s, 1.0);
    let reads = |s: &State| s.extras.audit.as_ref().expect("audit stays open").last_read;
    let first = reads(&s);
    assert!(first.is_some());
    s.pane_to_summary();
    ticks(&mut s, 60.0);
    assert_eq!(reads(&s), first, "hidden: not read");
    assert!(s.extras.wake(&s.view(), s.terminals_showing(), false).is_none(), "and nothing wakes for it");
    s.show_manager_in_pane(crate::features::shell::ManagerPaneTab::Terminal);
    ticks(&mut s, 70.0);
    assert_ne!(reads(&s), first, "shown again: read");

    s.open_tools();
    ticks(&mut s, 80.0);
    s.launch_tool(Some("ai.discobox.diff"), false);
    ticks(&mut s, 81.0);
    ticks(&mut s, 82.0);
    let due = |s: &State| s.extras.session.as_ref().expect("the session stays open").screen_wake();
    let first = due(&s);
    assert!(first.is_some(), "a running session is read again");
    s.pane_to_summary();
    ticks(&mut s, 160.0);
    assert_eq!(due(&s), first, "hidden: not read");
    s.show_manager_in_pane(crate::features::shell::ManagerPaneTab::Terminal);
    ticks(&mut s, 170.0);
    assert_ne!(due(&s), first, "shown again: read");
}

/// The demo opens no editor, and its button says so by being off.
#[test]
fn the_demos_editor_button_is_off() {
    let mut rt = at(open_box("demo-ui"), 1320.0);
    press(&mut rt, "editor-picker");
    assert!(rt.popup_menu().is_none());
}

/// The box menu has everything the header may have no room for.
#[test]
fn the_box_menu_has_the_editors_and_the_tools() {
    let mut rt = at(lab_box("demo-ui", &[Editor::VSCode]), 1000.0);
    press(&mut rt, "box-more");
    for id in ["editor-vscode", "locate-vscode", "audit", "tools", "copy-id"] {
        assert!(offers(&rt, id), "{id}");
    }
}

/// The buttons act only on the box the header shows.
#[test]
fn an_action_for_another_box_does_nothing() {
    for op in [r#""editorMenu""#, r#""toolsMenu""#, r#""openEditor","editor":"vscode""#] {
        let mut rt = at(lab_box("demo-ui", &[Editor::VSCode]), 1320.0);
        let action = json_action(&format!(
            r#"{{"type":"workspace","action":{{"op":{op},"key":{{"host":"demo","box":"demo-api"}}}}}}"#
        ));
        rt.update(|s, tx| apply(s, action, Some(tx)));
        assert!(rt.popup_menu().is_none() && rt.state.editor.intent.is_none(), "{op}");
    }
}

/// P3: each confirmation's button is keyed by the launch it was drawn for.
#[test]
fn the_start_and_ssh_confirmations_are_keyed_by_their_launch() {
    for (stage, button) in [(Stage::Start, "editor-start-open~"), (Stage::Ssh, "editor-ssh-ready~")] {
        let key = |id: &str| {
            let mut s = open_box(id);
            s.demo_editor_confirmation(stage.clone());
            key_starting(&runtime(s), button).expect("the confirmation")
        };
        assert_eq!(key("demo-api"), key("demo-api"), "{button}");
        assert_ne!(key("demo-api"), key("demo-ui"), "{button}");
    }
}

/// P3: what the header offers by name is keyed by the box and what it does, so a press held while
/// another box opens, or while Stop becomes Start, lands on nothing.
#[test]
fn the_named_editor_and_the_primary_action_are_keyed_by_their_box() {
    let keys = |id: &str, editor| {
        let rt = at(lab_box(id, &[editor]), 1900.0);
        let key = |prefix| key_starting(&rt, prefix).expect("in the header");
        (key("open-preferred-editor~"), key("box-primary~"))
    };
    let ui = keys("demo-ui", Editor::VSCode);
    assert_eq!(ui, keys("demo-ui", Editor::VSCode));
    let (other_editor, other_primary) = keys("demo-worker-triage", Editor::VSCode);
    assert!(ui.0 != other_editor && ui.1 != other_primary, "another task");
    assert_ne!(ui.0, keys("demo-ui", Editor::Zed).0, "another editor");

    let mut rt = at(lab_box("demo-ui", &[Editor::VSCode]), 1900.0);
    for key in [ui.0, ui.1] {
        rt.state.select(BoxRef::new("demo", "demo-ui"));
        rt.invalidate();
        rt.frame(rt.state.now + 0.1);
        let (x, y) = rt.find(&key).expect("drawn");
        rt.pointer_down(x, y);
        rt.state.select(BoxRef::new("demo", "demo-worker-triage"));
        rt.invalidate();
        rt.frame(rt.state.now + 0.2);
        rt.pointer_up(x, y);
        rt.frame(rt.state.now + 0.3);
        assert!(rt.state.editor.intent.is_none() && rt.state.notice.is_none(), "{key}");
        assert!(rt.state.action_sheet().is_none() && rt.state.boxes.pending().is_empty(), "{key}");
    }
}

/// From wide to narrow the name goes first, then the tools button, then the editor button; the
/// box menu never leaves the window.
#[test]
fn a_narrow_header_drops_the_editor_and_tools_a_piece_at_a_time() {
    for id in ["demo-ui", "demo-manager", "demo-worker-triage"] {
        let mut last = 3;
        for width in (1000..=1900).rev().step_by(20) {
            let rt = at(lab_box(id, &[Editor::VSCode]), width as f32);
            let a11y = rt.a11y_json();
            let has = |key: &str| key_starting(&rt, key).is_some();
            let shown = [has("editor-picker"), has("workspace-tools-menu"), has("open-preferred-editor")];
            let now = shown.iter().filter(|on| **on).count();
            assert_eq!(shown, [now > 0, now > 1, now > 2], "{id} at {width}");
            assert!(now <= last, "{id} at {width}: a button came back");
            last = now;
            let edge = right_edge(&a11y, "box-more").expect("the task menu");
            assert!(edge <= f64::from(width), "{id} at {width}: the menu ends at {edge}");
        }
    }
}

/// A box opened from a link offers the editor used last, by name and first in the menu.
#[test]
fn a_linked_box_offers_the_last_editor_used() {
    let mut s = lab_box("demo-ui", &Editor::ALL);
    s.jobs.set_inline(true);
    s.prefs.last_box_editor = Some(Editor::Zed.id().into());
    s.receive_box_link("discobox:///demo-api");
    s.tick(1.0);
    assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some("demo-api"));
    assert!(s.editor.intent.is_none(), "a link shows the task; it opens no editor by itself");
    let mut rt = at(s, 1700.0);
    let a11y = rt.a11y_json();
    says(&a11y, &["Start and open ", " in Zed"]);
    press(&mut rt, "editor-picker");
    let first = rt.popup_menu().expect("the editor menu").entries().first().cloned();
    assert!(matches!(first, Some(rune::PopupEntry::Item(i)) if i.id() == "editor-zed"));
}
