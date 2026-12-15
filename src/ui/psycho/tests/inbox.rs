use super::*;

// The work inbox (`psycho/boxes/inbox.tsx`).

#[test]
fn scene_inbox() {
    let a11y = scene(demo("demo-ui", "services"));
    says(&a11y, &["Needs you, 2", "Investigate integration tests, Failed", "Native macOS workspace, Needs approval"]);
    assert_eq!(
        work::model(&demo("demo-ui", "services"), false).sections[0].leads.iter().map(|l| l.tasks).sum::<u32>(),
        1
    );
    let mut s = demo("demo-ui", "services");
    *s.hosts[0].loaded_mut() = false;
    says(&scene(s), &["Loading work…"]);
    let mut s = demo("demo-ui", "services");
    s.sidebar.search_mut().text = "zzzz-no-such-work".into();
    let a11y = scene(s);
    says(&a11y, &["No matching work"]);
    never_says(&a11y, &["Show all work"]);
}

#[test]
fn inbox_sections_collapse_and_filters_clear() {
    let mut rt = runtime(demo("demo-ui", "services"));
    press(&mut rt, "work-section-needsYou");
    assert!(rt.state.sidebar.inbox_collapsed().contains(&crate::work::WorkState::NeedsYou));
    rt.frame(1.0);
    assert!(rt.find("lead-demo-demo-ui").is_none(), "a collapsed section hides its leads");
    let mut s = demo("demo-ui", "services");
    s.sidebar.set_inbox_filter(crate::app::InboxFilter::Stopped);
    let mut rt = runtime(s);
    press(&mut rt, "clear-inbox-filter");
    assert_eq!(rt.state.sidebar.inbox_filter(), crate::app::InboxFilter::All);
}

#[test]
fn a_lead_row_opens_its_work_and_its_menu() {
    let mut s = demo("demo-ui", "services");
    s.selection.deselect();
    let mut rt = runtime(s);
    press(&mut rt, "lead-demo-demo-tests");
    assert_eq!(rt.state.selection.selected().cloned(), Some(BoxRef::new("demo", "demo-tests")));
    rt.frame(1.0);
    let (x, y) = rt.find("lead-demo-demo-ui").expect("row");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(1.1);
    assert!(rt.popup_menu().expect("the box menu").find("copy-id").is_some());
    assert_eq!(
        rt.state.selection.selected().cloned(),
        Some(BoxRef::new("demo", "demo-ui")),
        "the right click previews the box"
    );
    // A lead that doesn't resolve opens nothing.
    let mut s = demo("demo-ui", "services");
    apply(&mut s, json_action(r#"{"type":"openLead","key":{"host":"demo","box":"gone"}}"#), None);
    assert_eq!(s.selection.selected().cloned(), Some(BoxRef::new("demo", "demo-ui")));
}
