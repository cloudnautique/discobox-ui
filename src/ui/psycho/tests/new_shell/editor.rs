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

#[test]
fn the_tools_button_opens_audit_and_tools() {
    let mut rt = at(open_box("demo-ui"), 1320.0);
    press(&mut rt, "workspace-tools-menu");
    assert!(offers(&rt, "audit") && offers(&rt, "tools"));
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
    for kind in [r#""editorMenu""#, r#""toolsMenu""#, r#""openEditor","editor":"vscode""#] {
        let mut rt = at(lab_box("demo-ui", &[Editor::VSCode]), 1320.0);
        let action = json_action(&format!(r#"{{"type":{kind},"key":{{"host":"demo","box":"demo-api"}}}}"#));
        rt.update(|s, tx| apply(s, action, Some(tx)));
        assert!(rt.popup_menu().is_none() && rt.state.editor.intent.is_none(), "{kind}");
    }
}

/// P3: the confirmation's button is keyed by the launch it was drawn for.
#[test]
fn the_start_confirmation_is_keyed_by_its_launch() {
    let key = |id: &str| {
        let mut s = open_box(id);
        s.demo_editor_confirmation(Stage::Start);
        key_starting(&runtime(s), "editor-start-open~").expect("the confirmation")
    };
    assert_eq!(key("demo-api"), key("demo-api"));
    assert_ne!(key("demo-api"), key("demo-ui"));
}

/// From wide to narrow the name goes first, then the tools button, then the editor button; the
/// box menu never leaves the window.
#[test]
fn a_narrow_header_drops_the_editor_and_tools_a_piece_at_a_time() {
    for id in ["demo-ui", "demo-manager", "demo-worker-triage"] {
        let mut last = 3;
        for width in (1000..=1900).rev().step_by(20) {
            let a11y = at(lab_box(id, &[Editor::VSCode]), width as f32).a11y_json();
            let has = |key: &str| right_edge(&a11y, key).is_some();
            let shown = [has("editor-picker"), has("workspace-tools-menu"), has("open-preferred-editor")];
            let now = shown.iter().filter(|on| **on).count();
            assert_eq!(shown, [now > 0, now > 1, now > 2], "{id} at {width}");
            assert!(now <= last, "{id} at {width}: a button came back");
            last = now;
            let edge = right_edge(&a11y, "box-more").expect("the box menu");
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
    assert!(s.editor.intent.is_none(), "a link shows the box; it opens no editor by itself");
    let mut rt = at(s, 1700.0);
    let a11y = rt.a11y_json();
    says(&a11y, &["Start and open ", " in Zed"]);
    press(&mut rt, "editor-picker");
    let first = rt.popup_menu().expect("the editor menu").entries().first().cloned();
    assert!(matches!(first, Some(rune::PopupEntry::Item(i)) if i.id() == "editor-zed"));
}
