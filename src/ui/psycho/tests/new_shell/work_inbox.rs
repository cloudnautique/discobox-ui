use super::*;
use crate::features::shell::Page;
use crate::features::work_inbox::InboxFilter;
use crate::work::WorkState;

// The Work page (`psycho/work/inbox.tsx`).

fn inbox() -> State {
    let mut s = shell();
    s.open_work();
    s.tick(0.0);
    s
}

#[test]
fn scene_work_inbox() {
    let a11y = scene(inbox());
    says(&a11y, &["Work inbox", "Needs you, ", "Investigate integration tests, Failed"]);
    says(&a11y, &["Native macOS workspace, "]);
    let model = work::model(&inbox(), false);
    let lead = model.sections.iter().flat_map(|s| &s.leads).find(|l| l.key.id == "demo-ui").expect("the lead");
    assert_eq!(lead.tasks, 1);
    assert!(model.sections.windows(2).all(|w| w[0].state < w[1].state), "sections are in the inbox's order");
    let mut s = inbox();
    *s.hosts[0].loaded_mut() = false;
    says(&scene(s), &["Loading work…"]);
    let mut s = inbox();
    s.edit_host_inventory("demo").unwrap().boxes_mut().clear();
    let a11y = scene(s);
    says(&a11y, &["No work yet"]);
    never_says(&a11y, &["Show all work"]);
}

#[test]
fn the_sidebar_opens_work_and_a_box_leaves_it() {
    let mut rt = runtime(open_box("demo-ui"));
    press(&mut rt, "nav-work");
    assert_eq!(rt.state.shell.page(), Page::Work);
    assert!(rt.state.selection.selected().is_none());
    assert!(shell::model(&rt.state, false).work && !shell::model(&rt.state, false).home);
    press(&mut rt, "nav-home");
    assert!(shell::model(&rt.state, false).home && !shell::model(&rt.state, false).work);
    press(&mut rt, "nav-work");
    rt.state.select(BoxRef::new("demo", "demo-tests"));
    rt.state.tick(1.0);
    assert_eq!(rt.state.shell.page(), Page::Box);
    assert!(!rt.state.task_rail_visible());
}

#[test]
fn sections_collapse_and_filters_narrow_and_clear() {
    let mut rt = runtime(inbox());
    press(&mut rt, "work-section-needsYou");
    assert!(rt.state.work_inbox.is_collapsed(WorkState::NeedsYou));
    rt.frame(1.0);
    assert!(rt.find("lead-demo-demo-tests").is_none(), "a collapsed section hides its leads");
    press(&mut rt, "work-section-needsYou");

    press(&mut rt, "work-filter-1");
    assert_eq!(rt.state.work_inbox.filter(), InboxFilter::NeedsYou);
    assert!(rt.state.inbox_families().iter().all(|f| f.state() == WorkState::NeedsYou));
    assert!(rt.find("lead-demo-demo-tests").is_some());

    // Nothing matches: the page says so, and offers the way back.
    rt.state.edit_host_inventory("demo").unwrap().boxes_mut().retain(|b| b.id == "demo-tests");
    press(&mut rt, "work-filter-2");
    says(&rt.a11y_json(), &["No matching work"]);
    press(&mut rt, "clear-inbox-filter");
    assert_eq!(rt.state.work_inbox.filter(), InboxFilter::All);
}

/// Filtered to Stopped, the section is what was asked for: its title is no button, and pressing it
/// leaves *All* with Stopped folded as before.
#[test]
fn the_stopped_filter_shows_its_section_without_changing_how_all_folds_it() {
    let mut s = inbox();
    let mut boxes = s.edit_host_inventory("demo").unwrap();
    let mut stopped = boxes.boxes_mut().iter().find(|b| b.id == "demo-api").expect("a stopped task").clone();
    stopped.id = "demo-stopped-lead".into();
    stopped.parent_sandbox_id = None;
    boxes.boxes_mut().push(stopped);
    let lead = "lead-demo-demo-stopped-lead";
    let mut rt = runtime(s);
    press(&mut rt, "work-filter-4");
    assert!(rt.find(lead).is_some());
    press(&mut rt, "work-section-stopped");
    assert!(rt.find(lead).is_some());
    press(&mut rt, "work-filter-0");
    assert!(rt.find("work-section-stopped").is_some() && rt.find(lead).is_none(), "still folded under All");
    press(&mut rt, "work-section-stopped");
    assert!(rt.find(lead).is_some());
}

#[test]
fn a_lead_row_opens_its_work_and_its_menu_leaves_the_page_alone() {
    let mut rt = runtime(inbox());
    let (x, y) = rt.find("lead-demo-demo-ui").expect("row");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(1.1);
    assert!(rt.popup_menu().expect("the task menu").find("copy-id").is_some());
    rt.resolve_popup(None).unwrap();
    rt.state.tick(1.2);
    assert_eq!((rt.state.shell.page(), rt.state.selection.selected()), (Page::Work, None));

    press(&mut rt, "lead-demo-demo-ui");
    assert_eq!(rt.state.selection.selected().cloned(), Some(BoxRef::new("demo", "demo-ui")));
    rt.frame(1.5);
    assert!(rt.state.task_rail_visible() && rt.a11y_json().contains("Tasks · "), "its tasks come with it");

    // A lead that doesn't resolve opens nothing.
    let mut s = inbox();
    let gone = r#"{"type":"work","action":{"op":"openLead","key":{"host":"demo","box":"gone"}}}"#;
    apply(&mut s, json_action(gone), None);
    assert!(s.selection.selected().is_none() && !s.task_rail.is_open());
}

/// A manager opens from Work with its terminal in the pane beside its chat.
#[test]
fn a_manager_opens_from_work_on_its_terminal() {
    let mut s = inbox();
    let families = s.work_families();
    let manager = families.iter().find(|f| {
        s.find_box(&BoxRef::new(&f.lead.host, &f.lead.b.id)).is_some_and(crate::features::managers::is_manager)
            && f.has_tasks()
    });
    let target = manager.map(|f| BoxRef::new(&f.lead.host, &f.lead.b.id)).expect("the demo has a manager");
    s.select(target.clone());
    s.pane_to_summary();
    s.open_work();
    s.open_lead(target);
    assert_eq!(s.manager_tab(), ManagerTab::Chat);
    assert_eq!(
        s.pane_shows(),
        Some(crate::features::shell::PaneShows::Manager(crate::features::shell::ManagerPaneTab::Terminal))
    );
}
