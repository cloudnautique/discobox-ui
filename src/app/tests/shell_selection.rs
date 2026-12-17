//! Selecting in the new shell's sidebar reaches only the rows it draws (cx:t69), and ↑/↓ walk
//! them in the order they are drawn. Since Act 6 those rows are the managers: every other task is
//! on the Tasks page.

use super::*;
use rune::Mods;

/// The demo with the Tasks page's boxes: two managers, so two rows, and tasks under each.
fn tasks_host(id: &str, name: &str) -> Host {
    Host::new(id, name, "demo://", true, Arc::new(DemoClient::new(false).with_tasks()))
}

fn shell() -> State {
    connected(vec![tasks_host("local", "This Computer")], Prefs::default())
}

fn ids(rows: &[BoxRef]) -> Vec<&str> {
    rows.iter().map(|r| r.id.as_str()).collect()
}

/// The sidebar's rows are the managers, and nothing else: a task, which the sidebar no longer
/// draws, is never picked by a range.
#[test]
fn a_range_picks_managers_and_never_a_task() {
    let mut s = shell();
    let rows = s.shell_rows();
    assert_eq!(ids(&rows), ["demo-manager", "demo-web-manager"]);
    s.click_box_row(rows[0].clone(), Mods::default());
    s.click_box_row(rows[1].clone(), Mods { shift: true, ..Mods::default() });
    assert_eq!(s.selection.picks(), rows.as_slice());
}

/// ↑/↓ go from manager to manager as the sidebar draws them, and stop at the ends.
#[test]
fn the_arrows_walk_the_sidebar_in_drawn_order() {
    let mut s = shell();
    s.select(r("demo-manager"));
    s.select_relative(1);
    assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some("demo-web-manager"));
    s.select_relative(1);
    assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some("demo-web-manager"), "stops at the last row");
    s.select_relative(-1);
    s.select_relative(-1);
    assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some("demo-manager"), "stops at the first row");
}

/// An arrow from a task (which the sidebar doesn't draw) or from Home, with nothing selected,
/// starts at the first row drawn.
#[test]
fn the_arrows_start_at_the_top_from_a_task_or_from_nowhere() {
    let mut s = shell();
    s.select(r("demo-worker-triage"));
    s.select_relative(1);
    assert_eq!(
        s.selection.selected().map(|b| b.id.as_str()),
        Some("demo-manager"),
        "a task the sidebar doesn't draw starts at the top"
    );
    s.selection.deselect();
    s.select_relative(-1);
    assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some("demo-manager"), "nothing selected: the top");
}

/// `S 0` opens the panel at Services (its ports), not Details.
#[test]
fn the_services_chord_opens_the_panel_at_services() {
    use crate::features::shell::PanelTab;
    let mut s = shell();
    s.select(r("demo-ui"));
    crate::input::run_command(&mut s, crate::keys::Command::Services, &mut rune::Tx::default());
    assert!(s.panel_showing(), "the chord opens the panel");
    assert_eq!(s.shell.panel().tab(), PanelTab::Services);
}

#[test]
fn select_all_in_the_new_shell_leaves_out_a_folded_section() {
    let mut s = shell();
    s.select_all_boxes();
    assert_eq!(ids(s.selection.picks()), ["demo-manager", "demo-web-manager"], "every manager, no task");
    s.selection.clear_picks();
    s.toggle_sidebar_section("managers");
    s.select_all_boxes();
    assert!(s.selection.picks().is_empty(), "Managers is folded: its rows aren't picked");
}

#[test]
fn folding_a_section_takes_its_picks_out_of_a_bulk_action() {
    let mut s = shell();
    s.select_all_boxes();
    assert_eq!(s.visible_box_selection().len(), 2);
    s.toggle_sidebar_section("managers");
    assert!(s.visible_box_selection().is_empty(), "folded rows are not acted on");
    assert_eq!(s.selection.picks().len(), 2, "the picks themselves stay for when it opens");
}

#[test]
fn the_box_menu_acts_on_the_picks_only_when_its_box_is_one_of_them() {
    let mut s = connected(vec![tasks_host("a", "A"), tasks_host("b", "B")], Prefs::default());
    let rows = s.shell_rows();
    let (a, b, c) = (rows[0].clone(), rows[1].clone(), rows[2].clone());
    s.click_box_row(a.clone(), Mods::default());
    s.click_box_row(b.clone(), Mods { cmd: true, ..Mods::default() });
    assert_eq!(crate::ui::actions::menu_targets(&s, &a), vec![a.clone(), b.clone()]);
    assert_eq!(crate::ui::actions::menu_targets(&s, &b), vec![a.clone(), b.clone()]);
    // A row outside the picks has a menu for its own box, while the picks still stand.
    assert_eq!(crate::ui::actions::menu_targets(&s, &c), vec![c.clone()]);
    assert_eq!(s.selection.picks(), [a.clone(), b.clone()].as_slice());
    // A right click on it then picks it alone, as classic did.
    s.context_click_box_row(c.clone());
    assert_eq!(s.selection.picks(), std::slice::from_ref(&c));
}

#[test]
fn picked_boxes_archive_together_through_one_sheet() {
    use crate::features::boxes::Action;
    let mut s = shell();
    let rows = s.shell_rows();
    let (a, b) = (rows[0].clone(), rows[1].clone());
    s.click_box_row(a.clone(), Mods::default());
    s.click_box_row(b.clone(), Mods { cmd: true, ..Mods::default() });
    let picked = s.visible_box_selection();
    assert_eq!(picked, vec![a.clone(), b.clone()]);
    s.open_box_action(Action::Archive, picked.clone());
    assert_eq!(s.action_sheet().expect("the archive sheet").targets().len(), 2);
    assert!(s.boxes.pending().is_empty(), "nothing runs until it is confirmed");
    s.boxes.close_sheet();
    s.archive_via_sheet(&picked);
    for t in &picked {
        assert!(s.host("local").unwrap().find(&t.id).unwrap().is_archived(), "{t:?}");
    }
}

/// The bar is drawn from the picks, so Select All extends them on their own computer, whatever
/// computer was active last (t1).
#[test]
fn select_all_stays_on_the_computer_of_the_picks() {
    let mut s = connected(vec![tasks_host("a", "A"), tasks_host("b", "B")], Prefs::default());
    let on_b: Vec<BoxRef> = s.shell_rows().into_iter().filter(|r| r.host == "b").collect();
    assert_eq!(on_b.len(), 2, "{on_b:?}");
    s.click_box_row(on_b[0].clone(), Mods::default());
    s.set_scope(Some("a".into()));
    s.set_scope(None);
    assert_eq!(s.active_host().map(|h| h.id().to_owned()).as_deref(), Some("a"), "A was active last");
    s.select_all_boxes();
    let picked = s.visible_box_selection();
    assert_eq!(picked, on_b, "every row on B, and nothing on A");
}

/// Pick two, archive the open one: Delete still offers to purge it, as it did before the picks
/// (t3). The other pick isn't archived, so the picks can't be purged and don't block it.
#[test]
fn delete_purges_the_open_box_when_the_picks_cannot_be_purged() {
    let mut s = shell();
    let rows = s.shell_rows();
    let n = rows.len();
    let (other, open) = (rows[n - 2].clone(), rows[n - 1].clone());
    s.click_box_row(other.clone(), Mods::default());
    s.click_box_row(open.clone(), Mods { cmd: true, ..Mods::default() });
    assert_eq!(s.selection.selected(), Some(&open));
    s.archive_via_sheet(std::slice::from_ref(&open));
    for _ in 0..10 {
        s.refresh_host("local");
        s.tick(1.0);
        if s.host("local").unwrap().find(&open.id).is_some_and(crate::model::Sandbox::can_purge) {
            break;
        }
    }
    assert!(s.host("local").unwrap().find(&open.id).is_some_and(crate::model::Sandbox::can_purge));
    assert_eq!(s.visible_box_selection(), vec![other.clone()], "the archived task left the rows");
    assert!(crate::ui::actions::open_purge_for_selection(&mut s), "the purge sheet opens");
    let targets: Vec<&BoxRef> = s.action_sheet().unwrap().targets().iter().map(|t| &t.id).collect();
    assert_eq!(targets, vec![&open]);
}
