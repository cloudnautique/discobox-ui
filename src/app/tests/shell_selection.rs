//! Selecting in the new shell's sidebar reaches only the rows it draws (cx:t69).

use super::*;
use crate::prefs::ShellLayout;
use rune::Mods;

fn shell() -> State {
    let prefs = Prefs { shell_layout: ShellLayout::Managers, ..Prefs::default() };
    connected(vec![demo_host("local", "This Computer")], prefs)
}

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
    assert!(s.visible_box_selection().iter().all(|p| !tree_workers.contains(p)));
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
}
