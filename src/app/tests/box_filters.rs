//! Search, filters and grouping of the sidebar's box list (`features/sidebar`).

use super::*;
use crate::client::Client;
use crate::features::sidebar::ActivityFilter;
use crate::prefs::Grouping;

fn find(s: &mut State, words: &str) {
    s.sidebar.search_mut().replace_text(words);
}

fn drawn(s: &State) -> Vec<String> {
    s.shell_rows().into_iter().map(|r| r.id).collect()
}

fn group_names(s: &State) -> Vec<String> {
    s.sidebar_listing().groups.iter().map(|g| g.name.clone()).collect()
}

/// The demo with two boxes archived and purgeable.
fn with_archived() -> State {
    let mut s = demo();
    s.archive_via_sheet(&[r("demo-api"), r("demo-tests")]);
    for _ in 0..10 {
        s.refresh_host("local");
        s.tick(1.0);
    }
    assert_eq!(s.listed_archived().len(), 2);
    s
}

#[test]
fn search_takes_every_word_from_any_field_and_keeps_a_workers_manager() {
    let mut s = demo();
    let all = drawn(&s);
    find(&mut s, "THIS COMPUTER pagINATion");
    assert_eq!(drawn(&s), ["demo-api"], "the computer's name is searched, without case");
    assert_eq!(s.sidebar_listing().boxes[0].depth, 0, "its parent is hidden, so it is a root");
    find(&mut s, "triage");
    assert_eq!(drawn(&s), ["demo-manager", "demo-worker-triage"], "the manager says whose task it is");
    find(&mut s, "terraform-manager nothing-like-it");
    assert!(drawn(&s).is_empty(), "every word must match");
    find(&mut s, "   ");
    assert_eq!(drawn(&s), all, "spaces are no search");
}

/// Each field is searched on its own account: the words below are in one field of one box.
#[test]
fn search_finds_a_box_by_any_one_of_its_fields() {
    let mut s = demo();
    let fields = [
        ("repository", serde_json::json!({"config": {"source": {"url": "https://example.test/quartz/lantern.git"}}})),
        (
            "branch",
            serde_json::json!({"runtime": {"agentStatus": {"sources": [{"slug": "primary", "branch": "fix/marmot"}]}}}),
        ),
        ("harness", serde_json::json!({"config": {"model": "m"}, "harnessConfig": {"name": "Heron Harness"}})),
        ("model", serde_json::json!({"config": {"model": "walrus-9"}, "harnessConfig": {"name": "h"}})),
        ("tag value", serde_json::json!({"meta": {"tags": {"ticket": "ZEBRA-41"}}})),
    ];
    {
        let mut host = s.edit_host_inventory("local").unwrap();
        for (id, mut json) in fields.clone() {
            json["id"] = id.into();
            json["displayName"] = "Plain".into();
            host.boxes_mut().push(serde_json::from_value(json).unwrap());
        }
    }
    let words = ["QUARTZ/lantern", "marmot", "heron", "walrus", "zebra-41"];
    for ((id, _), words) in fields.iter().zip(words) {
        find(&mut s, words);
        assert_eq!(drawn(&s), [*id], "{words}");
    }
    find(&mut s, "ticket");
    assert!(drawn(&s).is_empty(), "a tag's key is not searched: that is the tag filter's");
}

struct Recorder {
    demo: DemoClient,
    asked: std::sync::Mutex<Vec<Operation>>,
}

impl Client for Recorder {
    fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
        self.asked.lock().unwrap().push(request.operation);
        self.demo.perform(request)
    }
}

/// Finding boxes works on what is already listed: no computer is asked anything.
#[test]
fn searching_filtering_and_grouping_send_nothing() {
    let server = Arc::new(Recorder { demo: DemoClient::new(false), asked: Default::default() });
    let mut s = connected(vec![Host::new("local", "This Computer", "demo://", true, server.clone())], Prefs::default());
    let asked = || server.asked.lock().unwrap().len();
    for _ in 0..8 {
        s.tick(0.0);
    }
    let before = asked();
    assert!(before > 0, "the recorder sees what the app asks");
    let mut all_listed = |change: &mut dyn FnMut(&mut State)| {
        change(&mut s);
        s.sidebar_listing();
        s.tick(0.0);
        assert_eq!(asked(), before, "{:?}", server.asked.lock().unwrap().last());
    };
    for words in ["t", "triage", "no such task", ""] {
        all_listed(&mut |s| find(s, words));
    }
    for filter in ActivityFilter::ALL {
        all_listed(&mut |s| s.sidebar.set_filter(filter));
    }
    all_listed(&mut |s| s.sidebar.toggle_tag_filter("job=review"));
    all_listed(&mut |s| s.sidebar.set_tag_match_all(false));
    all_listed(&mut |s| s.sidebar.clear_filters());
    for grouping in Grouping::ALL {
        all_listed(&mut |s| s.set_grouping(grouping, Some("job".into())));
        all_listed(&mut |s| s.toggle_group("review"));
    }
}

#[test]
fn a_hidden_box_in_the_middle_of_a_tree_leaves_the_one_below_under_its_nearest_shown_ancestor() {
    let mut s = demo();
    {
        let mut host = s.edit_host_inventory("local").unwrap();
        let boxes = host.boxes_mut();
        let mut below = boxes.iter().find(|b| b.id == "demo-tests").unwrap().clone();
        below.id = "below".into();
        below.display_name = "Workspace below".into();
        below.parent_sandbox_id = Some("demo-api".into());
        boxes.push(below);
    }
    find(&mut s, "workspace");
    let list = s.sidebar_listing();
    let rows: Vec<_> = list.boxes.iter().map(|n| (n.b.id.as_str(), n.depth)).collect();
    assert_eq!(rows, [("demo-ui", 0), ("below", 1)]);
}

#[test]
fn search_resolves_a_moved_list_by_identity_and_reads_an_edited_one_again() {
    let mut s = demo();
    find(&mut s, "pagination");
    assert_eq!(drawn(&s), ["demo-api"]);
    let revision = s.sidebar.index_revision().unwrap();
    find(&mut s, "this computer");
    assert!(drawn(&s).len() > 1);
    assert_eq!(s.sidebar.index_revision().unwrap(), revision, "typing doesn't build the index again");
    find(&mut s, "pagination");
    s.hosts[0].boxes_mut().reverse();
    assert_eq!(drawn(&s), ["demo-api"]);
    *s.edit_host_inventory("local").unwrap().name_mut() = "Renamed computer".into();
    find(&mut s, "this computer");
    assert!(drawn(&s).is_empty());
    find(&mut s, "RENAMED pagination");
    assert_eq!(drawn(&s), ["demo-api"]);
}

#[test]
fn state_filters_show_running_needing_attention_or_archived_boxes() {
    let mut s = with_archived();
    s.sidebar.set_filter(ActivityFilter::Running);
    assert_eq!(drawn(&s), ["demo-manager", "demo-worker-triage", "demo-ui"]);
    assert!(s.listed_archived().is_empty());
    s.sidebar.set_filter(ActivityFilter::Archived);
    assert!(drawn(&s).is_empty());
    assert_eq!(s.listed_archived().len(), 2);

    // Failed, and (as its light says) running with a request waiting on it.
    let host = Host::new("local", "This Computer", "demo://", true, Arc::new(DemoClient::new(true)));
    let mut s = connected(vec![host], Prefs::default());
    s.sidebar.set_filter(ActivityFilter::NeedsAttention);
    s.refresh_approvals();
    s.tick(0.0);
    assert!(s.approvals.count_for_box("local", "demo-ui") > 0);
    assert_eq!(drawn(&s), ["demo-tests", "demo-ui"]);
}

#[test]
fn tag_filters_match_all_or_any() {
    let mut s = demo();
    s.sidebar.toggle_tag_filter("branch");
    assert_eq!(drawn(&s), ["demo-ui"]);
    s.sidebar.toggle_tag_filter("job=review");
    assert!(drawn(&s).is_empty());
    s.sidebar.set_tag_match_all(false);
    assert_eq!(drawn(&s), ["demo-ui", "demo-api"], "key=value is an exact match");
    s.sidebar.clear_filters();
    assert!(!s.sidebar.narrowed() && s.sidebar.tag_filters().is_empty());
}

#[test]
fn tag_selectors_are_every_key_and_value_once() {
    let s = demo();
    let v = s.view();
    let all = s.sidebar.tag_selectors(&v);
    assert!(all.contains(&"job".to_owned()) && all.contains(&"job=review".to_owned()));
    assert_eq!(all.iter().filter(|t| *t == "repository").count(), 1);
    assert!(s.sidebar.tag_keys(&v).iter().all(|k| !k.contains('=')));
}

#[test]
fn groups_take_every_box_and_no_groups_go_last() {
    let mut s = demo();
    let mut all = drawn(&s);
    all.sort();
    for g in [Grouping::Repository, Grouping::Harness, Grouping::State, Grouping::None] {
        s.set_grouping(g, None);
        assert!(s.sidebar_listing().managers.is_empty());
        let mut grouped = drawn(&s);
        grouped.sort();
        assert_eq!(grouped, all, "{g:?} lists every task once, managers and tasks too");
    }
    s.set_grouping(Grouping::State, None);
    assert_eq!(group_names(&s), ["Needs attention", "Running", "Stopped"], "what needs you first");
    s.set_grouping(Grouping::Tag, Some("job".into()));
    assert_eq!(group_names(&s).last().map(String::as_str), Some("No job"));
    s.set_grouping(Grouping::Parent, None);
    assert_eq!(s.sidebar_listing().managers.len(), 1, "back to the managers' tree");
}

/// A file can say *tag* without a key: there is nothing to group by.
#[test]
fn grouping_by_tag_without_a_key_is_the_managers_tree() {
    let mut s = demo();
    s.prefs.box_grouping = Grouping::Tag;
    assert_eq!(s.sidebar_listing().managers.len(), 1);
}

#[test]
fn collapsed_groups_are_keyed_by_scope_and_grouping_and_open_while_searching() {
    let mut s = demo();
    s.set_grouping(Grouping::Repository, None);
    let group = group_names(&s)[0].clone();
    let before = drawn(&s).len();
    s.toggle_group(&group);
    assert_eq!(s.prefs.collapsed_computer_repository_groups, vec![format!("all\nrepository\n\n{group}")]);
    assert!(!s.sidebar_listing().groups[0].open);
    assert!(drawn(&s).len() < before, "the arrow keys skip what is folded away");
    find(&mut s, "this computer");
    assert_eq!(drawn(&s).len(), before, "a match is never folded away");
    find(&mut s, "");
    s.set_grouping(Grouping::State, None);
    assert!(s.sidebar_listing().groups.iter().all(|g| g.open), "another grouping has its own");
}

/// The tag stays chosen after the list is grouped by something else: a fold must not depend on it.
#[test]
fn folds_survive_a_trip_through_a_tag_grouping() {
    let mut s = demo();
    let folded = |s: &State| {
        let list = s.sidebar_listing();
        list.groups.iter().filter(|g| !g.open).map(|g| g.name.clone()).collect::<Vec<_>>()
    };
    s.set_grouping(Grouping::Repository, None);
    let repository = group_names(&s)[0].clone();
    s.toggle_group(&repository);
    s.set_grouping(Grouping::Tag, Some("job".into()));
    s.toggle_group("review");
    s.set_grouping(Grouping::Repository, None);
    assert_eq!(folded(&s), std::slice::from_ref(&repository));
    s.set_grouping(Grouping::Tag, Some("branch".into()));
    assert!(folded(&s).is_empty(), "each tag has its own folds");
    s.set_grouping(Grouping::Tag, Some("job".into()));
    assert_eq!(folded(&s), ["review"]);
    s.set_grouping(Grouping::Repository, None);
    s.toggle_group(&repository);
    assert!(folded(&s).is_empty(), "it opens again");
    assert_eq!(s.prefs.collapsed_computer_repository_groups, ["all\ntag\njob\nreview"]);
}

#[test]
fn a_fold_belongs_to_the_computer_in_scope() {
    let mut s = connected(vec![demo_host("a", "Alpha"), demo_host("b", "Beta")], Prefs::default());
    s.set_grouping(Grouping::Repository, None);
    s.set_scope(Some("b".into()));
    let group = group_names(&s)[0].clone();
    s.toggle_group(&group);
    assert_eq!(s.prefs.collapsed_computer_repository_groups, [format!("b\nrepository\n\n{group}")]);
    assert!(!s.sidebar_listing().groups[0].open);
    for other in [Some("a".to_owned()), None] {
        s.set_scope(other.clone());
        assert!(s.sidebar_listing().groups.iter().all(|g| g.open), "{other:?}");
    }
    s.set_scope(Some("b".into()));
    assert!(!s.sidebar_listing().groups[0].open);
}

#[test]
fn a_search_opens_collapsed_sections_without_forgetting_they_are_collapsed() {
    let mut s = demo();
    s.toggle_sidebar_section("boxes");
    assert!(!drawn(&s).contains(&"demo-api".to_owned()));
    find(&mut s, "pagination");
    assert_eq!(drawn(&s), ["demo-api"]);
    find(&mut s, "");
    assert!(!drawn(&s).contains(&"demo-api".to_owned()));
}

#[test]
fn the_selected_box_is_pinned_while_filters_hide_it_and_arrows_walk_what_is_drawn() {
    let mut s = demo();
    s.select(r("demo-ui"));
    assert!(s.sidebar_listing().current.is_none());
    find(&mut s, "triage");
    assert_eq!(s.sidebar_listing().current.map(|(_, b)| b.id.as_str()), Some("demo-ui"));
    assert_eq!(drawn(&s), ["demo-ui", "demo-manager", "demo-worker-triage"]);
    s.select_relative(1);
    assert_eq!(s.selection.selected(), Some(&r("demo-manager")));
    s.select_relative(5);
    assert_eq!(s.selection.selected(), Some(&r("demo-worker-triage")), "never a hidden task");
}

/// *Current box* keeps its place after a click on a match, names the box that is open, and goes
/// when the list is narrowed differently.
#[test]
fn the_pin_is_held_until_the_list_is_narrowed_differently() {
    let mut s = demo();
    let pin = |s: &State| s.sidebar_listing().current.map(|(_, b)| b.id.clone());
    s.select(r("demo-ui"));
    find(&mut s, "triage");
    for id in ["demo-worker-triage", "demo-manager"] {
        s.select(r(id));
        assert_eq!(pin(&s).as_deref(), Some(id));
        assert_eq!(drawn(&s), ["demo-manager", "demo-worker-triage"], "one stop for the arrow keys");
    }
    find(&mut s, "triage 4");
    assert_eq!(pin(&s), None);
    find(&mut s, "triage");
    assert_eq!(pin(&s), None, "the same words again don't bring it back");
    s.select(r("demo-worker-triage"));
    assert_eq!(pin(&s), None, "a selection made without a pin doesn't bring one back");
    s.sidebar.set_filter(ActivityFilter::Running);
    s.select(r("demo-manager"));
    assert_eq!(pin(&s), None, "nor does a match opened from a list that had none");
}

/// Select All takes `matching`: the pin is on screen, but the search left it out.
#[test]
fn the_pinned_box_is_never_among_the_matching_ones() {
    let mut s = with_archived();
    for pinned in ["demo-ui", "demo-api"] {
        find(&mut s, "");
        s.select(r(pinned));
        assert_eq!(s.sidebar_listing().matching(), s.shell_rows(), "nothing is pinned in a full list");
        find(&mut s, "triage");
        assert_eq!(s.shell_rows()[0], r(pinned), "the arrow keys reach it");
        assert_eq!(s.sidebar_listing().matching(), [r("demo-manager"), r("demo-worker-triage")], "{pinned}");
    }
    find(&mut s, "no such task");
    assert!(s.sidebar_listing().matching().is_empty());
}

/// Opens `pinned`, then searches for other boxes, so it is drawn only as *Current box*.
fn with_pinned(pinned: &str) -> State {
    let mut s = with_archived();
    s.select(r(pinned));
    find(&mut s, "triage");
    assert_eq!(s.sidebar_listing().current.map(|(_, b)| b.id.as_str()), Some(pinned));
    assert_eq!(drawn(&s), [pinned, "demo-manager", "demo-worker-triage"], "the arrow keys still reach the pin");
    s
}

/// Select All picks what the search let through, never the open box it left out (#103 review, t7).
#[test]
fn select_all_leaves_out_a_pinned_live_box() {
    let mut s = with_pinned("demo-ui");
    s.select_all_boxes();
    assert_eq!(s.selection.picks(), [r("demo-manager"), r("demo-worker-triage")]);
}

#[test]
fn select_all_leaves_out_a_pinned_archived_box() {
    let mut s = with_pinned("demo-api");
    assert!(s.host("local").unwrap().find("demo-api").unwrap().is_archived());
    s.select_all_boxes();
    assert_eq!(s.selection.picks(), [r("demo-manager"), r("demo-worker-triage")]);
}

/// A range can't start at the pin: ⇧-click picks the row alone, and the next one ranges from there.
#[test]
fn a_range_leaves_out_the_pinned_box() {
    let shift = rune::Mods { shift: true, ..Default::default() };
    for pinned in ["demo-ui", "demo-api"] {
        let mut s = with_pinned(pinned);
        s.click_box_row(r("demo-worker-triage"), shift);
        assert_eq!(s.selection.picks(), [r("demo-worker-triage")], "{pinned}");
        s.click_box_row(r("demo-manager"), shift);
        assert_eq!(s.selection.picks(), [r("demo-manager"), r("demo-worker-triage")], "{pinned}");
    }
}

/// The computer in scope still decides which boxes there are.
#[test]
fn filters_stay_within_the_computer_in_scope() {
    let hosts = vec![demo_host("a", "Alpha"), demo_host("b", "Beta")];
    let mut s = connected(hosts, Prefs::default());
    find(&mut s, "pagination");
    assert_eq!(s.shell_rows(), [BoxRef::new("a", "demo-api"), BoxRef::new("b", "demo-api")]);
    s.prefs.scope = Some("b".into());
    assert_eq!(s.shell_rows(), [BoxRef::new("b", "demo-api")]);
}

/// A tick the search hides is not purged and not counted; *Select all* ticks only what shows.
#[test]
fn a_hidden_archived_box_is_never_ticked_or_purged() {
    let mut s = with_archived();
    s.boxes.set_picks(vec![r("demo-tests")]);
    find(&mut s, "pagination");
    assert_eq!(s.listed_archived(), [r("demo-api")]);
    crate::ui::psycho::boxes::purge_picked(&mut s);
    assert!(s.action_sheet().is_none(), "the only tick is out of view");
    s.pick_all_archived();
    assert_eq!(s.boxes.picks(), [r("demo-tests"), r("demo-api")], "the hidden tick stays as it was");
    crate::ui::psycho::boxes::purge_picked(&mut s);
    let sheet = s.boxes.take_sheet().expect("the Purge sheet");
    assert_eq!(sheet.targets().iter().map(|t| t.id.clone()).collect::<Vec<_>>(), [r("demo-api")]);
    s.pick_all_archived();
    assert_eq!(s.boxes.picks(), [r("demo-tests")], "unticking leaves it too");
}
