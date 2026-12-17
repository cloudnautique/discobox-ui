//! The sidebar's bulk bar: two or more picked managers, Select All and Actions…. (Since Act 6
//! the sidebar's rows are managers; tasks are on the Tasks page.)

use super::*;
use rune::Mods;

/// The demo with both its managers picked (⌘/Ctrl-click), on Home.
fn picked() -> State {
    let mut s = tasks_shell();
    s.click_box_row(BoxRef::new("demo", "demo-manager"), Mods::default());
    s.click_box_row(BoxRef::new("demo", "demo-web-manager"), Mods { cmd: true, ..Mods::default() });
    s
}

/// [`picked`], with demo-ui made a manager too: a third row.
fn three_managers() -> State {
    let mut s = picked();
    if let Some(b) = s.edit_host_inventory("demo").expect("the demo").boxes_mut().iter_mut().find(|b| b.id == "demo-ui")
    {
        b.meta
            .get_or_insert_with(Default::default)
            .tags
            .get_or_insert_with(Default::default)
            .insert("manager".into(), String::new());
    }
    s
}

#[test]
fn scene_bulk_bar() {
    let a11y = scene(picked());
    says(
        &a11y,
        &[
            "2 selected",
            "Select All",
            "Actions…",
            "click to select tasks. Bulk actions apply to one computer at a time.",
        ],
    );
    // One picked box is a selection, not a bulk one.
    let mut s = tasks_shell();
    s.click_box_row(BoxRef::new("demo", "demo-manager"), Mods::default());
    never_says(&scene(s), &["selected", "Actions…"]);
}

#[test]
fn select_all_picks_every_row_the_sidebar_draws() {
    let mut rt = runtime(three_managers());
    press(&mut rt, "select-all-boxes");
    rt.frame(rt.state.now + 0.3);
    let all = rt.state.visible_box_selection();
    assert_eq!(all.len(), 3, "every manager, and no task: {all:?}");
    assert!(all.contains(&BoxRef::new("demo", "demo-web-manager")));
    let m = crate::ui::psycho::bulk::model(&rt.state).expect("the bar");
    assert_eq!(m.count as usize, all.len());
}

#[test]
fn actions_lists_what_every_picked_box_allows_and_opens_one_sheet_for_them_all() {
    let mut rt = runtime(picked());
    press(&mut rt, "bulk-actions");
    rt.frame(rt.state.now + 0.1);
    let menu = rt.popup_menu().expect("the Actions… menu");
    assert!(menu.find("archive").is_some(), "both managers can be archived");
    assert!(menu.find("start").is_none(), "both are running, so Start isn't offered");
    assert!(menu.find("purge").is_none(), "neither is archived, so neither can be purged");
    rt.resolve_popup(Some("archive")).unwrap();
    rt.frame(rt.state.now + 0.1);
    let sheet = rt.state.action_sheet().expect("the archive sheet");
    assert_eq!(sheet.targets().len(), 2);
    assert!(rt.state.boxes.pending().is_empty(), "nothing runs until it is confirmed");
}

#[test]
fn the_box_menu_on_a_picked_row_names_the_selected_boxes() {
    // The first manager's row: at the top, so the bar at the foot never covers it.
    let mut rt = runtime(picked());
    rt.frame(0.01);
    let (x, y) = rt.find("side-box-demo-demo-manager").expect("row");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.02);
    let menu = rt.popup_menu().expect("the task menu");
    let archive = menu.find("archive").expect("Archive");
    assert_eq!(archive.title(), "Archive 2 Selected Tasks…");
    assert!(menu.find("rename").is_none(), "Rename is for one task");
}

/// P3: the bar is keyed by the boxes it was drawn for, so a press begun on it can't land on a
/// bar for other boxes.
#[test]
fn the_bar_is_keyed_by_what_it_shows() {
    let a = crate::ui::psycho::bulk::model(&picked()).unwrap().bind;
    let mut s = three_managers();
    s.click_box_row(BoxRef::new("demo", "demo-ui"), Mods { cmd: true, ..Mods::default() });
    let b = crate::ui::psycho::bulk::model(&s).unwrap().bind;
    assert_ne!(a, b);
    assert_eq!(a, crate::ui::psycho::bulk::model(&picked()).unwrap().bind);
}

/// The header's ⋯ acts on its own box even while boxes are picked: only a sidebar row's menu
/// passes the picks (t2).
#[test]
fn the_header_menu_acts_on_its_own_box_whatever_is_picked() {
    let mut rt = runtime(picked());
    assert_eq!(rt.state.visible_box_selection().len(), 2);
    press(&mut rt, "box-more");
    rt.frame(rt.state.now + 0.1);
    let menu = rt.popup_menu().expect("the task menu");
    assert_eq!(menu.find("archive").expect("Archive").title(), "Archive…");
    assert!(menu.find("rename").is_some(), "Rename stays");
}
