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
