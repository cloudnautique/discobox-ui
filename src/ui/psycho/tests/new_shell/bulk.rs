//! The sidebar's bulk bar: two or more picked boxes, Select All and Actions….

use super::*;
use rune::Mods;

/// The demo with its plain Boxes picked (⌘/Ctrl-click), on Home.
fn picked() -> State {
    let mut s = shell();
    s.click_box_row(BoxRef::new("demo", "demo-api"), Mods::default());
    s.click_box_row(BoxRef::new("demo", "demo-tests"), Mods { cmd: true, ..Mods::default() });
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
    let mut s = shell();
    s.click_box_row(BoxRef::new("demo", "demo-api"), Mods::default());
    never_says(&scene(s), &["selected", "Actions…"]);
}

#[test]
fn select_all_picks_every_row_the_sidebar_draws() {
    let mut rt = runtime(picked());
    press(&mut rt, "select-all-boxes");
    rt.frame(rt.state.now + 0.3);
    let all = rt.state.visible_box_selection();
    assert!(all.len() > 2, "{all:?}");
    assert!(all.contains(&BoxRef::new("demo", "demo-manager")));
    let m = crate::ui::psycho::bulk::model(&rt.state).expect("the bar");
    assert_eq!(m.count as usize, all.len());
}

#[test]
fn actions_lists_what_every_picked_box_allows_and_opens_one_sheet_for_them_all() {
    let mut rt = runtime(picked());
    press(&mut rt, "bulk-actions");
    rt.frame(rt.state.now + 0.1);
    let menu = rt.popup_menu().expect("the Actions… menu");
    assert!(menu.find("archive").is_some(), "a stopped task and a failed one can both be archived");
    assert!(menu.find("start").is_none(), "the failed task can't start, so Start isn't offered for both");
    assert!(menu.find("purge").is_none(), "neither is archived, so neither can be purged");
    rt.resolve_popup(Some("archive")).unwrap();
    rt.frame(rt.state.now + 0.1);
    let sheet = rt.state.action_sheet().expect("the archive sheet");
    assert_eq!(sheet.targets().len(), 2);
    assert!(rt.state.boxes.pending().is_empty(), "nothing runs until it is confirmed");
}

#[test]
fn the_box_menu_on_a_picked_row_names_the_selected_boxes() {
    // The manager's row: at the top, so the bar at the foot never covers it.
    let mut s = shell();
    s.click_box_row(BoxRef::new("demo", "demo-manager"), Mods::default());
    s.click_box_row(BoxRef::new("demo", "demo-api"), Mods { cmd: true, ..Mods::default() });
    let mut rt = runtime(s);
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
    let mut s = picked();
    s.click_box_row(BoxRef::new("demo", "demo-manager"), Mods { cmd: true, ..Mods::default() });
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
