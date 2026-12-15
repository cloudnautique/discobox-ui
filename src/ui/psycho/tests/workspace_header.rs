use super::*;

// The workspace header and stopped bar (`psycho/workspace/header.tsx`).

#[test]
fn scene_workspace_header() {
    let a11y = scene(demo("demo-ui", "services"));
    says(&a11y, &["Native macOS workspace", "Files", "Desktop", "Stop", "Box actions", "Workspace tools"]);
    never_says(&a11y, &["Box stopped"]);
    let a11y = scene(demo("demo-api", "services"));
    says(&a11y, &["Start", "Box stopped", "Start Box", "Saved terminal output is read-only."]);
    let mut s = demo("demo-api", "services");
    s.boxes.put_pending(&BoxRef::new("demo", "demo-api"), "start");
    says(&scene(s), &["Starting box…", "Waiting for Discobox to finish preparing this box."]);
    let mut s = demo("demo-ui", "services");
    s.files.set_visible(true);
    says(&scene(s), &["Terminal"]);
    let mut s = demo("demo-ui", "services");
    s.editor.installed = crate::editor::Editor::ALL[..1].to_vec();
    says(&scene(s), &[crate::editor::Editor::ALL[0].name()]);
}

#[test]
fn header_buttons_act_on_the_selected_box() {
    let mut rt = runtime(demo("demo-ui", "services"));
    press(&mut rt, "workspace-files");
    assert!(rt.state.files.visible());
    press(&mut rt, "stop");
    let sheet = rt.state.action_sheet().expect("Stop asks first");
    assert!(sheet.action == crate::features::boxes::Action::Stop);
    let mut rt = runtime(demo("demo-ui", "services"));
    press(&mut rt, "box-more");
    assert!(rt.popup_menu().expect("the box menu").find("copy-id").is_some());
}

#[test]
fn header_menus_open_rust_popups() {
    let mut rt = runtime(demo("demo-ui", "services"));
    press(&mut rt, "workspace-tools-menu");
    assert!(rt.popup_menu().expect("the tools menu").find("audit").is_some());
}

#[test]
fn start_box_needs_the_selected_box() {
    let mut s = demo("demo-api", "services");
    apply(
        &mut s,
        json_action(r#"{"type":"boxes","action":{"kind":"start","key":{"host":"demo","box":"demo-ui"}}}"#),
        None,
    );
    assert!(s.boxes.pending().is_empty(), "not the box the header shows");
    let mut rt = runtime(demo("demo-api", "services"));
    press(&mut rt, "start-selected");
    assert!(
        rt.state.boxes.pending().iter().any(|(b, a)| b.id == "demo-api" && a == "start")
            || rt.state.selected_box().is_some_and(|(_, b)| b.has_running_runtime()),
        "the stopped bar starts the box"
    );
}

// The Settings window's scripted pages (`settings.rs`, `psycho/settings/pages.tsx`).
/// Typed text has ink in the light theme: a text input that sets no color draws Rune's default,
/// white, which a light canvas hides.
#[test]
fn typed_text_shows_in_the_light_theme() {
    use crate::ui::parity;
    let Some(gpu) = parity::gpu() else { return };
    let mut s = demo("demo-ui", "services");
    *s.sidebar.search_mut() = rune::TextEdit::new("demo");
    let frame = parity::render(&gpu, s, parity::SIZE, false);
    parity::keep("light-typed-search", &frame);
    let darkest = parity::darkest_in(&frame, "Find a box").expect("the sidebar search");
    assert!(darkest < 128, "the sidebar search's typed text is invisible in light (darkest {darkest})");
}
