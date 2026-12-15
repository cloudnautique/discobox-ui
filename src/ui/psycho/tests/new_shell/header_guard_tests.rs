//! Header B asks for box actions through `boxes` actions. A script can only open the
//! confirmation sheet (or start the box on show); the guard that decides is Rust's.

use super::*;
use crate::ui::psycho::boxes;

/// A box action from a script only opens its confirmation, and only for a real, available one.
#[test]
fn a_box_action_from_a_script_only_opens_its_confirmation() {
    let mut s = open_box("demo-ui");
    boxes::apply(
        &mut s,
        json_action(
            r#"{"type":"boxes","action":{"kind":"confirm","key":{"host":"demo","box":"demo-api"},"action":"start"}}"#,
        ),
        None,
    );
    let sheet = s.action_sheet().expect("the confirmation sheet");
    assert_eq!(sheet.targets().len(), 1);
    assert!(sheet.started.is_none() && s.boxes.pending().is_empty(), "nothing runs until confirmed");
    // Unavailable actions, unknown ids and missing boxes are refused.
    for bad in [
        r#"{"type":"boxes","action":{"kind":"confirm","key":{"host":"demo","box":"demo-ui"},"action":"start"}}"#,
        r#"{"type":"boxes","action":{"kind":"confirm","key":{"host":"demo","box":"demo-api"},"action":"explode"}}"#,
        r#"{"type":"boxes","action":{"kind":"confirm","key":{"host":"nope","box":"demo-api"},"action":"start"}}"#,
    ] {
        let mut s = open_box("demo-ui");
        boxes::apply(&mut s, json_action(bad), None);
        assert!(s.action_sheet().is_none(), "{bad} opened a sheet");
    }
}

/// Start names the box the header shows; any other is refused.
#[test]
fn start_box_needs_the_selected_box() {
    let mut s = open_box("demo-api");
    crate::ui::psycho::workspace::apply(
        &mut s,
        json_action(r#"{"type":"boxes","action":{"kind":"start","key":{"host":"demo","box":"demo-ui"}}}"#),
        None,
    );
    assert!(s.boxes.pending().is_empty(), "not the box the header shows");
    let mut rt = runtime(open_box("demo-api"));
    press(&mut rt, "box-primary");
    assert!(
        rt.state.boxes.pending().iter().any(|(b, a)| b.id == "demo-api" && a == "start")
            || rt.state.selected_box().is_some_and(|(_, b)| b.has_running_runtime()),
        "the header's Start starts the box"
    );
}

/// Stop asks first: the header's button opens the sheet and sends nothing.
#[test]
fn the_headers_stop_opens_its_sheet_and_sends_nothing() {
    let mut rt = runtime(open_box("demo-ui"));
    press(&mut rt, "box-primary");
    let sheet = rt.state.action_sheet().expect("Stop asks first");
    assert!(sheet.action == crate::features::boxes::Action::Stop);
    assert!(rt.state.boxes.pending().is_empty(), "nothing was sent before the confirmation");
    let mut rt = runtime(open_box("demo-ui"));
    press(&mut rt, "box-more");
    assert!(rt.popup_menu().expect("the box menu").find("copy-id").is_some());
}
