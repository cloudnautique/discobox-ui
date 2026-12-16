//! sec2:t21/t28/t51: *Recognise existing managers?* lists the managers it would record, and
//! records exactly the ones it listed and the person left ticked.

use super::*;
use crate::ledger::Purpose;

fn question(s: &State) -> Option<crate::ui::psycho::home::HomeNeed> {
    home::model(s, 1200.0, false).needs.into_iter().find(|n| n.id == "recognise")
}

fn ids(n: &crate::ui::psycho::home::HomeNeed) -> Vec<(String, String)> {
    n.rows.iter().map(|r| (r.key.host.clone(), r.key.id.clone())).collect()
}

fn with_managers(names: &[&str]) -> State {
    let mut s = shell();
    for (i, name) in names.iter().enumerate() {
        let mut b = s.hosts[0].boxes().iter().find(|b| crate::features::managers::is_manager(b)).unwrap().clone();
        b.id = format!("extra-manager-{i}");
        b.display_name = (*name).to_owned();
        s.hosts[0].boxes_mut().push(b);
    }
    s
}

fn recorded(s: &State, id: &str) -> bool {
    s.ledger.has(&s.hosts[0].server_key(), id, Purpose::Manager)
}

#[test]
fn the_question_lists_each_manager_by_clean_name_and_computer_none_ticked() {
    let s = with_managers(&["Plain manager", "Evil\u{202E} one\nsecond line"]);
    let n = question(&s).expect("the question");
    assert!(n.rows.len() >= 3, "the demo's own and the two added: {}", n.rows.len());
    assert!(n.rows.iter().all(|r| !r.ticked), "none start ticked");
    assert!(n.rows.iter().all(|r| r.computer == s.hosts[0].name()));
    let names: Vec<_> = n.rows.iter().map(|r| r.name.as_str()).collect();
    assert!(names.contains(&"Plain manager"), "{names:?}");
    assert!(names.contains(&"Evil onesecond line"), "controls and direction marks are gone: {names:?}");
    assert!(names.iter().all(|n| !n.chars().any(|c| c.is_control() || c == '\u{202E}')));
}

#[test]
fn recognise_records_exactly_the_ids_listed_and_ticked() {
    let mut s = with_managers(&["Keep", "Skip"]);
    let n = question(&s).unwrap();
    let keep = n.rows.iter().find(|r| r.name == "Keep").unwrap().key.clone();
    s.toggle_recognise_manager(keep.host.clone(), keep.id.clone());
    let n = question(&s).unwrap();
    assert!(n.rows.iter().find(|r| r.name == "Keep").unwrap().ticked);
    s.recognise_managers(ids(&n));
    for r in &n.rows {
        assert_eq!(recorded(&s, &r.key.id), r.name == "Keep", "{}", r.name);
    }
    assert!(s.prefs.managers_recognised_asked, "either answer ends it");
}

/// A box that tags itself `manager` after the list was drawn is not on it, so it isn't recorded.
#[test]
fn a_manager_that_appears_after_the_list_is_never_recorded() {
    let mut s = with_managers(&["Listed"]);
    let drawn = ids(&question(&s).unwrap());
    for (host, id) in &drawn {
        s.toggle_recognise_manager(host.clone(), id.clone());
    }
    let mut late = s.hosts[0].boxes().iter().find(|b| crate::features::managers::is_manager(b)).unwrap().clone();
    late.id = "tagged-itself-later".into();
    s.hosts[0].boxes_mut().push(late);
    s.recognise_managers(drawn.clone());
    assert!(!recorded(&s, "tagged-itself-later"));
    assert!(drawn.iter().all(|(_, id)| recorded(&s, id)), "the listed ones are");
}

/// What the press carries is only a claim: ids that were never listed (any box, any computer) and
/// ones the person unticked are ignored.
#[test]
fn ids_that_were_not_listed_or_were_unticked_are_ignored() {
    let mut s = with_managers(&["Listed"]);
    let n = question(&s).unwrap();
    let plain = s.hosts[0].boxes().iter().find(|b| !crate::features::managers::is_manager(b)).unwrap().id.clone();
    let mut claim = ids(&n);
    claim.push(("demo".into(), plain.clone()));
    claim.push(("elsewhere".into(), "any".into()));
    let first = n.rows[0].key.clone();
    let second = n.rows[1].key.clone();
    s.toggle_recognise_manager(second.host.clone(), second.id.clone());
    s.recognise_managers(claim);
    assert!(!recorded(&s, &plain), "a task that isn't a listed manager");
    assert!(!recorded(&s, &first.id), "listed but never ticked");
    assert!(recorded(&s, &second.id), "ticked and listed");
}

#[test]
fn not_now_records_nothing_and_a_long_list_is_cut() {
    let names: Vec<String> = (0..30).map(|i| format!("manager {i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut s = with_managers(&refs);
    let n = question(&s).unwrap();
    assert_eq!(n.rows.len(), 20);
    assert!(n.detail.as_deref().is_some_and(|d| d.contains("more aren’t listed")), "{:?}", n.detail);
    s.recognise_managers(Vec::new());
    assert!(n.rows.iter().all(|r| !recorded(&s, &r.key.id)));
    assert!(question(&s).is_none());
}

/// P3 (cx3:t2): Recognise's key follows the ticks it was drawn with, so a press begun before a
/// tick changed lands on nothing.
#[test]
fn the_recognise_button_changes_key_when_a_tick_changes() {
    let mut rt = runtime(with_managers(&["Keep", "Skip"]));
    rt.frame(0.25);
    let before = key_starting(&rt, "home-need-go-recognise").expect("Recognise is drawn");
    let first = question(&rt.state).unwrap().rows[0].key.clone();
    rt.state.toggle_recognise_manager(first.host.clone(), first.id.clone());
    rt.invalidate();
    rt.frame(0.5);
    let after = key_starting(&rt, "home-need-go-recognise").expect("Recognise is drawn");
    assert_ne!(before, after);
}

/// sec3:t9, t10. A blank name and names two managers share can't be told apart on a row, so each
/// says its box's short id; a name that is alone says nothing more.
#[test]
fn blank_and_identical_names_show_the_short_box_id() {
    let s = with_managers(&["\u{202E}\n", "Twin", "Twin", "Alone"]);
    let n = question(&s).unwrap();
    let names: Vec<_> = n.rows.iter().map(|r| r.name.clone()).collect();
    let short = |id: &str| id.chars().skip(id.chars().count() - 6).collect::<String>();
    assert!(names.contains(&format!("Unnamed manager ({})", short("extra-manager-0"))), "{names:?}");
    assert!(names.contains(&format!("Twin ({})", short("extra-manager-1"))), "{names:?}");
    assert!(names.contains(&format!("Twin ({})", short("extra-manager-2"))), "{names:?}");
    assert!(names.contains(&"Alone".to_owned()), "{names:?}");
    let unique: std::collections::BTreeSet<_> = names.iter().collect();
    assert_eq!(unique.len(), names.len(), "no two rows read alike: {names:?}");
}

/// cx4:t6, t15, t16. A rename changes both buttons' keys; and a literal name that spells another
/// row's generated label still leaves every row reading differently.
#[test]
fn recognise_and_not_now_follow_the_names_shown_and_no_two_rows_read_alike() {
    let mut rt = runtime(with_managers(&["Keep", "Skip"]));
    rt.frame(0.25);
    let keys = |rt: &Runtime<State>| {
        (
            key_starting(rt, "home-need-go-recognise").expect("Recognise"),
            key_starting(rt, "home-need-later-recognise").expect("Not now"),
        )
    };
    let before = keys(&rt);
    rt.state.hosts[0].boxes_mut().iter_mut().find(|b| b.id == "extra-manager-1").unwrap().display_name =
        "Renamed".into();
    rt.invalidate();
    rt.frame(0.5);
    let after = keys(&rt);
    assert_ne!(before.0, after.0, "Recognise follows the names");
    assert_ne!(before.1, after.1, "so does Not now");

    // Twin, Twin and a name that spells the label the first Twin would get.
    let s = with_managers(&["Twin", "Twin", "Twin (ager-0)"]);
    let rows = question(&s).unwrap().rows;
    let labels: Vec<_> = rows.iter().map(|r| format!("{} · {}", r.name, r.computer)).collect();
    let unique: std::collections::BTreeSet<_> = labels.iter().collect();
    assert_eq!(unique.len(), labels.len(), "{labels:?}");
}

/// cx5:t11. Labels the last two steps would make can themselves be spelled by other rows: the
/// final labels are chosen against the whole set.
#[test]
fn a_final_label_never_equals_another_rows() {
    let s = with_managers(&[
        "Twin",
        "Twin",
        "Twin (ager-0)",
        "Twin (ager-0) [demo/extra-manager-0]",
        "Twin (ager-0) [demo/extra-manager-0] #2",
    ]);
    let rows = question(&s).unwrap().rows;
    let labels: Vec<_> = rows.iter().map(|r| format!("{} · {}", r.name, r.computer)).collect();
    let unique: std::collections::BTreeSet<_> = labels.iter().collect();
    assert_eq!(unique.len(), labels.len(), "{labels:?}");
}

/// cx5:t16. How many more aren't listed is on the card, so it is part of what Recognise and
/// Not now were drawn for: another unlisted manager changes both keys.
#[test]
fn the_hidden_count_is_part_of_the_recognise_keys() {
    let names: Vec<String> = (0..25).map(|i| format!("manager {i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut rt = runtime(with_managers(&refs));
    rt.frame(0.25);
    let keys = |rt: &Runtime<State>| {
        (
            key_starting(rt, "home-need-go-recognise").expect("Recognise"),
            key_starting(rt, "home-need-later-recognise").expect("Not now"),
        )
    };
    let before = keys(&rt);
    let mut extra =
        rt.state.hosts[0].boxes().iter().find(|b| crate::features::managers::is_manager(b)).unwrap().clone();
    extra.id = "extra-manager-late".into();
    extra.display_name = "late".into();
    rt.state.hosts[0].boxes_mut().push(extra);
    rt.invalidate();
    rt.frame(0.5);
    let after = keys(&rt);
    assert_eq!(question(&rt.state).unwrap().rows.len(), 20, "the same twenty are listed");
    assert_ne!(before.0, after.0, "Recognise follows the hidden count");
    assert_ne!(before.1, after.1, "so does Not now");
}
