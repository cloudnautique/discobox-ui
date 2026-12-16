//! Selecting in the new shell's sidebar reaches only the rows it draws (cx:t69), and ↑/↓ walk
//! them in the order they are drawn.

use super::*;
use rune::Mods;

fn shell() -> State {
    connected(vec![demo_host("local", "This Computer")], Prefs::default())
}

fn ids(rows: &[BoxRef]) -> Vec<&str> {
    rows.iter().map(|r| r.id.as_str()).collect()
}

/// A range is built from the rows on screen: what the sidebar has folded away is skipped.
#[test]
fn a_range_does_not_pick_boxes_the_sidebar_has_folded_away() {
    let mut s = shell();
    let tree_workers: Vec<BoxRef> = {
        let tree = crate::features::managers::derive(s.scoped_hosts());
        tree.managers.iter().flat_map(|m| m.workers.iter().map(|n| BoxRef::new(n.host.id(), &n.b.id))).collect()
    };
    assert!(!tree_workers.is_empty(), "the demo has a manager with workers");
    let manager = {
        let tree = crate::features::managers::derive(s.scoped_hosts());
        BoxRef::new(tree.managers[0].host.id(), &tree.managers[0].b.id)
    };
    let plain = {
        let tree = crate::features::managers::derive(s.scoped_hosts());
        let n = tree.boxes.last().expect("a plain box");
        BoxRef::new(n.host.id(), &n.b.id)
    };
    s.toggle_sidebar_section(&format!("workers:{}/{}", manager.host, manager.id));
    assert!(tree_workers.iter().all(|w| !s.shell_rows().contains(w)), "the folded workers are not rows");
    s.click_box_row(manager.clone(), Mods::default());
    s.click_box_row(plain.clone(), Mods { shift: true, ..Mods::default() });
    let picked = s.selection.picks().to_vec();
    assert!(picked.contains(&manager) && picked.contains(&plain));
    assert!(tree_workers.iter().all(|w| !picked.contains(w)), "the range skipped what is folded away: {picked:?}");
}

/// ↑/↓ go manager, its workers, then the plain boxes, as the sidebar draws them, and stop at the
/// ends. The expected order is written out, not read from `shell_rows`.
#[test]
fn the_arrows_walk_the_sidebar_in_drawn_order() {
    let mut s = shell();
    let order = ["demo-manager", "demo-worker-reviews", "demo-worker-triage", "demo-tests", "demo-ui", "demo-api"];
    assert_eq!(ids(&s.shell_rows()), order, "the rows the sidebar draws");
    s.select(r(order[0]));
    for next in &order[1..] {
        s.select_relative(1);
        assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some(*next));
    }
    s.select_relative(1);
    assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some("demo-api"), "stops at the last row");
    for prev in order[..order.len() - 1].iter().rev() {
        s.select_relative(-1);
        assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some(*prev));
    }
    s.select_relative(-1);
    assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some("demo-manager"), "stops at the first row");
}

/// A folded section's rows are not on the way, and an arrow from a box that is folded away (or
/// from Home, with nothing selected) starts at the first row drawn.
#[test]
fn the_arrows_skip_folded_rows_and_start_at_the_top_from_nowhere() {
    let mut s = shell();
    s.select(r("demo-manager"));
    s.toggle_sidebar_section("workers:local/demo-manager");
    s.select_relative(1);
    assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some("demo-tests"), "the folded workers are skipped");
    s.select(r("demo-worker-triage"));
    s.select_relative(1);
    assert_eq!(
        s.selection.selected().map(|b| b.id.as_str()),
        Some("demo-manager"),
        "a box the sidebar doesn't draw starts at the top"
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
    s.toggle_sidebar_section("boxes");
    s.select_all_boxes();
    let tree = crate::features::managers::derive(s.scoped_hosts());
    let plain: Vec<BoxRef> = tree.boxes.iter().map(|n| BoxRef::new(n.host.id(), &n.b.id)).collect();
    assert!(!plain.is_empty());
    assert!(s.selection.picks().iter().all(|p| !plain.contains(p)), "Boxes is folded: its rows aren't picked");
    // It did pick: every row still drawn, the manager and its workers.
    let shown = s.shell_rows();
    assert!(shown.len() > 1, "{shown:?}");
    assert_eq!(s.selection.picks(), shown.as_slice());
}

#[test]
fn folding_a_section_takes_its_picks_out_of_a_bulk_action() {
    let mut s = shell();
    s.select_all_boxes();
    let all = s.visible_box_selection();
    assert!(all.len() > 2, "the demo draws several rows: {all:?}");
    let plain: Vec<BoxRef> = {
        let tree = crate::features::managers::derive(s.scoped_hosts());
        tree.boxes.iter().map(|n| BoxRef::new(n.host.id(), &n.b.id)).collect()
    };
    s.toggle_sidebar_section("boxes");
    let shown = s.visible_box_selection();
    assert!(shown.iter().all(|p| !plain.contains(p)), "folded rows are not acted on: {shown:?}");
    assert!(s.selection.picks().iter().any(|p| plain.contains(p)), "the picks themselves stay for when it opens");
}

#[test]
fn the_box_menu_acts_on_the_picks_only_when_its_box_is_one_of_them() {
    let mut s = shell();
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
    let n = rows.len();
    let (a, b) = (rows[n - 2].clone(), rows[n - 1].clone());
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
    let mut s = connected(vec![demo_host("a", "A"), demo_host("b", "B")], Prefs::default());
    let on_b: Vec<BoxRef> = s.shell_rows().into_iter().filter(|r| r.host == "b").collect();
    assert!(on_b.len() > 2, "{on_b:?}");
    s.click_box_row(on_b[0].clone(), Mods::default());
    s.click_box_row(on_b[1].clone(), Mods { cmd: true, ..Mods::default() });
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
    assert_eq!(s.visible_box_selection(), vec![other.clone()], "the archived box left the rows");
    assert!(crate::ui::actions::open_purge_for_selection(&mut s), "the purge sheet opens");
    let targets: Vec<&BoxRef> = s.action_sheet().unwrap().targets().iter().map(|t| &t.id).collect();
    assert_eq!(targets, vec![&open]);
}
