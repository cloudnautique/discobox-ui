use super::*;

// The box list (`psycho/boxes/list.tsx`).

fn boxes_mode(box_id: &str) -> State {
    let mut s = demo(box_id, "services");
    s.sidebar.set_mode(crate::app::SidebarMode::Boxes);
    s
}

#[test]
fn scene_box_list() {
    let a11y = scene(boxes_mode("demo-ui"));
    says(&a11y, &["Native macOS workspace, Running", "Review API pagination, Stopped"]);
    says(&a11y, &["acme/discobox-ui, 1 boxes", "Investigate integration tests, Needs attention"]);
    let mut s = boxes_mode("demo-ui");
    s.boxes.put_pending(&BoxRef::new("demo", "demo-api"), "start");
    let pending = boxes::model(&s).rows.into_iter().find_map(|r| match r {
        boxes::BoxRow::Box { item, .. } if item.key.id == "demo-api" => item.pending,
        _ => None,
    });
    assert_eq!(pending.as_deref(), Some("start"));
    scene(s);
    let mut s = boxes_mode("demo-ui");
    *s.hosts[0].loaded_mut() = false;
    says(&scene(s), &["Loading boxes…"]);
}

#[test]
fn scene_box_list_groupings() {
    for g in [crate::prefs::Grouping::None, crate::prefs::Grouping::Harness, crate::prefs::Grouping::State] {
        let mut s = boxes_mode("demo-ui");
        s.prefs.box_grouping = g;
        says(&scene(s), &["Native macOS workspace, Running"]);
    }
}

#[test]
fn an_empty_box_list_offers_to_clear_filters() {
    // With nothing selected: a selected box stays listed as the current box.
    let mut s = boxes_mode("demo-ui");
    s.selection.deselect();
    s.sidebar.search_mut().text = "zzzz-no-such-box".into();
    let a11y = scene(s);
    says(&a11y, &["No matching boxes"]);
    never_says(&a11y, &["Clear filters"]);
    let mut s = boxes_mode("demo-ui");
    s.selection.deselect();
    s.sidebar.search_mut().text = "zzzz-no-such-box".into();
    s.sidebar.set_filter(crate::app::ActivityFilter::Running);
    s.sidebar.add_tag_filter("team");
    let mut rt = runtime(s);
    press(&mut rt, "clear-filters");
    assert_eq!(rt.state.sidebar.filter(), crate::app::ActivityFilter::All);
    assert!(rt.state.sidebar.tag_filters().is_empty());
}

#[test]
fn box_rows_select_extend_and_toggle() {
    let mut rt = runtime(boxes_mode("demo-ui"));
    press(&mut rt, "box-demo-demo-api");
    assert_eq!(rt.state.selection.selected().cloned(), Some(BoxRef::new("demo", "demo-api")));
    let mut s = boxes_mode("demo-ui");
    apply(
        &mut s,
        json_action(r#"{"type":"selectBox","key":{"host":"demo","box":"demo-api"},"shift":false,"add":true}"#),
        None,
    );
    assert_eq!(s.selection.picks().len(), 2, "add keeps the previous box: {:?}", s.selection.picks());
    // A key that doesn't resolve changes nothing.
    apply(
        &mut s,
        json_action(r#"{"type":"selectBox","key":{"host":"demo","box":"gone"},"shift":false,"add":false}"#),
        None,
    );
    assert_eq!(s.selection.selected().cloned(), Some(BoxRef::new("demo", "demo-api")));
}

#[test]
fn group_headers_collapse() {
    let mut rt = runtime(boxes_mode("demo-ui"));
    press(&mut rt, "group-acme/discobox-ui");
    rt.frame(1.0);
    assert!(rt.find("box-demo-demo-ui").is_none(), "the group's box is hidden");
    press(&mut rt, "group-acme/discobox-ui");
    rt.frame(2.0);
    assert!(rt.find("box-demo-demo-ui").is_some());
}

#[test]
fn a_box_action_from_a_script_only_opens_its_confirmation() {
    let mut s = boxes_mode("demo-ui");
    apply(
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
        let mut s = boxes_mode("demo-ui");
        apply(&mut s, json_action(bad), None);
        assert!(s.action_sheet().is_none(), "{bad} opened a sheet");
    }
}

#[test]
fn a_right_click_on_a_box_row_opens_the_box_menu() {
    let mut rt = runtime(boxes_mode("demo-ui"));
    rt.frame(0.01);
    let (x, y) = rt.find("box-demo-demo-api").expect("row");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.02);
    let menu = rt.popup_menu().expect("the box menu");
    assert!(menu.find("copy-id").is_some());
}

#[test]
fn set_scope_needs_a_known_computer() {
    let mut s = boxes_mode("demo-ui");
    apply(&mut s, json_action(r#"{"type":"setScope","computer":"nope"}"#), None);
    assert_eq!(s.prefs.scope, None);
    apply(&mut s, json_action(r#"{"type":"setScope","computer":"demo"}"#), None);
    assert_eq!(s.prefs.scope.as_deref(), Some("demo"));
    apply(&mut s, json_action(r#"{"type":"setScope"}"#), None);
    assert_eq!(s.prefs.scope, None);
}
