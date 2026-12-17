//! The sidebar's search field, filter chips and groups, as drawn.

use super::*;
use crate::features::sidebar::ActivityFilter;
use crate::prefs::Grouping;
use rune::{Ime, Key, KeyEvent, Mods};

fn boxes(action: BoxesAction) -> Action {
    Action::Boxes { action }
}

#[test]
fn typing_narrows_the_list_and_escape_brings_it_back() {
    let mut rt = runtime(open_box("demo-manager"));
    press(&mut rt, "side-search");
    for c in "pagination".chars() {
        rt.ime(Ime::Commit(c.to_string()));
        rt.frame(0.5);
    }
    rt.frame(1.0);
    assert_eq!(rt.state.sidebar.search().text, "pagination", "the memoised sidebar takes the typing");
    assert!(rt.find("side-box-demo-demo-api").is_some());
    assert!(rt.find("side-box-demo-demo-ui").is_none() && rt.find("side-box-demo-demo-worker-triage").is_none());
    let a11y = rt.a11y_json();
    says(&a11y, &["Current task", "Tasks · 1", "Clear the search", "Needs you"]);
    never_says(&a11y, &["Tasks, 1, expanded"]);
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(1.1);
    assert_eq!(rt.state.sidebar.search().text, "");
    assert!(rt.find("side-box-demo-demo-ui").is_some());
    assert!(rt.find("side-search-clear").is_none());
}

#[test]
fn nothing_found_says_so_and_clears() {
    let mut s = shell();
    s.sidebar.search_mut().replace_text("no such task");
    s.sidebar.set_filter(ActivityFilter::Running);
    let mut rt = runtime(s);
    let a11y = rt.a11y_json();
    says(&a11y, &["No matching tasks", "Clear filters"]);
    never_says(&a11y, &["Show all computers", "Tasks you start yourself", "A manager follows"]);
    press(&mut rt, "side-clear-filters");
    assert!(!rt.state.sidebar.narrowed());
    assert!(rt.find("side-box-demo-demo-ui").is_some());
}

/// A double click's second press must land on the row of the first.
#[test]
fn opening_a_match_leaves_every_row_where_it_is() {
    let mut s = open_box("demo-api");
    s.sidebar.search_mut().replace_text("triage");
    // Tall enough that the match is in view above the sidebar's foot (Tasks, then Setup).
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 950.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let row = "side-box-demo-demo-worker-triage";
    let before = (rect_of(&rt, "side-current-box"), rect_of(&rt, row));
    press(&mut rt, row);
    rt.frame(rt.state.now + 1.0);
    assert_eq!(rt.state.selection.selected(), Some(&BoxRef::new("demo", "demo-worker-triage")));
    assert_eq!((rect_of(&rt, "side-current-box"), rect_of(&rt, row)), before);
    press(&mut rt, "side-box-demo-demo-manager");
    rt.frame(rt.state.now + 1.0);
    assert_eq!(rect_of(&rt, row), before.1, "a manager's row, with its avatar, takes the same room");
    press(&mut rt, "side-search-clear");
    rt.frame(rt.state.now + 1.0);
    assert!(rt.find("side-current-box").is_none());
}

#[test]
fn a_new_manager_can_be_started_while_the_list_is_narrowed() {
    for grouping in [Grouping::Parent, Grouping::Repository] {
        for words in ["triage", "pagination", "no such task"] {
            let mut s = shell();
            s.set_grouping(grouping, None);
            s.sidebar.search_mut().replace_text(words);
            let mut rt = runtime(s);
            assert!(rt.find("side-manager-add").is_some(), "{grouping:?}, {words}");
            says(
                &rt.a11y_json(),
                &["New manager", if grouping == Grouping::Parent { "Managers · " } else { "Tasks · " }],
            );
            press(&mut rt, "side-manager-add");
            assert!(matches!(rt.state.shell.page(), crate::features::shell::Page::Onboarding(_)));
        }
    }
}

#[test]
fn one_computer_without_a_match_offers_the_others() {
    let mut s = shell();
    let client = std::sync::Arc::new(crate::client::DemoClient::new(false));
    s.hosts.add(crate::app::Host::new("lab", "Lab", "demo://lab", true, client));
    s.connect_all();
    for t in 0..4 {
        s.tick(f64::from(t));
    }
    s.prefs.scope = Some("demo".into());
    s.sidebar.search_mut().replace_text("lab");
    let mut rt = runtime(s);
    press(&mut rt, "side-show-all");
    assert_eq!(rt.state.prefs.scope, None);
    assert!(rt.find("side-box-lab-demo-ui").is_some());
}

#[test]
fn each_filter_is_a_chip_with_its_own_remove() {
    let mut s = shell();
    s.sidebar.set_filter(ActivityFilter::Running);
    s.sidebar.toggle_tag_filter("branch");
    let mut rt = runtime(s);
    says(&rt.a11y_json(), &["Remove Running", "All:", "Remove branch"]);
    press(&mut rt, "side-filter-tag-branch-remove");
    assert!(rt.state.sidebar.tag_filters().is_empty());
    press(&mut rt, "side-filter-state-remove");
    assert!(!rt.state.sidebar.narrowed());
    // A remove for a tag that is already off doesn't put it on.
    apply(&mut rt.state, boxes(BoxesAction::RemoveFilter { tag: Some("branch".into()) }), None);
    assert!(rt.state.sidebar.tag_filters().is_empty());
}

#[test]
fn groups_replace_the_managers_tree_and_fold_from_their_headers() {
    let mut s = shell();
    s.set_grouping(Grouping::Repository, None);
    let mut rt = runtime(s);
    let a11y = rt.a11y_json();
    says(
        &a11y,
        &[
            "Tasks, 6, expanded",
            "acme/discobox-ui, 1 task",
            "terraform-manager",
            "Review API pagination",
            "New manager",
        ],
    );
    never_says(&a11y, &["Managers, "]);
    press(&mut rt, "side-group-head-acme/discobox-ui");
    assert!(rt.find("side-box-demo-demo-ui").is_none());
    says(&rt.a11y_json(), &["acme/discobox-ui, 1 task, needs you"]);
    press(&mut rt, "side-group-head-acme/discobox-ui");
    assert!(rt.find("side-box-demo-demo-ui").is_some());
}

/// A damaged file can say *tag* and no tag. The list is the managers' tree, and the button and
/// the menu say the same.
#[test]
fn a_tag_grouping_without_a_tag_reads_as_the_managers_tree() {
    for key in [None, Some(String::new())] {
        let mut s = shell();
        s.prefs.box_grouping = Grouping::Tag;
        s.prefs.box_grouping_tag_key = key;
        let model = crate::ui::psycho::shell::model(&s, false);
        assert!(!model.grouped && !model.find.active);
        assert_eq!(model.managers.len(), 1);
        s.set_grouping(Grouping::Tag, Some("job".into()));
        let model = crate::ui::psycho::shell::model(&s, false);
        assert!(model.grouped && model.find.active);
    }
}

#[test]
fn the_filter_menu_ticks_the_grouping_the_list_has() {
    let mut s = shell();
    s.prefs.box_grouping = Grouping::Tag;
    assert_eq!(ticked(s), ["filter:All tasks", "group:parent", "tagmode:all"]);
    let mut s = shell();
    s.set_grouping(Grouping::Tag, Some("job".into()));
    assert_eq!(ticked(s), ["filter:All tasks", "grouptag:job", "tagmode:all"]);
}

/// The ids the filter menu ticks, its submenus' too.
fn ticked(s: State) -> Vec<String> {
    use rune::{PopupEntry, PopupMenu};
    thread_local!(static SEEN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) });
    fn walk(menu: &PopupMenu, out: &mut Vec<String>) {
        for entry in menu.entries() {
            match entry {
                PopupEntry::Item(item) if item.is_checked() => out.push(item.id().to_owned()),
                PopupEntry::Submenu { menu, .. } => walk(menu, out),
                _ => {}
            }
        }
    }
    let mut rt = runtime(s);
    // macOS and Windows open a native menu, which the hook below never sees.
    rt.set_in_window_popup_menus(true);
    rt.set_on_popup_menu(Some(|_, request, _| {
        let mut ids = Vec::new();
        walk(request.menu(), &mut ids);
        SEEN.set(ids);
    }));
    press(&mut rt, "side-filter");
    SEEN.take()
}

#[test]
fn the_filter_menu_filters_and_groups() {
    let mut rt = runtime(shell());
    let mut pick = |id: &str| {
        press(&mut rt, "side-filter");
        rt.resolve_popup(Some(id)).unwrap_or_else(|e| panic!("{id}: {e:?}"));
        rt.frame(rt.state.now + 0.03);
    };
    pick("filter:Needs attention");
    pick("tag:job=review");
    pick("tagmode:any");
    pick("grouptag:job");
    let s = &rt.state;
    assert_eq!(s.sidebar.filter(), ActivityFilter::NeedsAttention);
    assert_eq!((s.sidebar.tag_filters(), s.sidebar.tag_match_all()), (&["job=review".to_owned()][..], false));
    assert_eq!((s.prefs.box_grouping, s.prefs.box_grouping_tag_key.as_deref()), (Grouping::Tag, Some("job")));
    assert!(s.save_at.is_some(), "the grouping is kept");
    press(&mut rt, "side-filter");
    rt.resolve_popup(Some("tags:clear")).unwrap();
    press(&mut rt, "side-filter");
    rt.resolve_popup(Some("group:repository")).unwrap();
    assert!(rt.state.sidebar.tag_filters().is_empty());
    assert!(rt.state.prefs.box_grouping == Grouping::Repository && rt.state.prefs.box_grouping_chosen);
}
