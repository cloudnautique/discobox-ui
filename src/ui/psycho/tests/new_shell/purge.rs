use super::*;

/// Archive a box the way the sheet does, and let the demo answer.
fn archive(s: &mut State, ids: &[&str]) {
    let targets: Vec<BoxRef> = ids.iter().map(|id| BoxRef::new("demo", id)).collect();
    s.archive_via_sheet(&targets);
    // The server archives for a moment before a box is archived and can be purged; read the
    // inventory until it has, as the app does while it polls.
    for _ in 0..10 {
        s.refresh_host("demo");
        s.tick(1.0);
        if ids.iter().all(|id| s.host("demo").unwrap().find(id).is_some_and(crate::model::Sandbox::can_purge)) {
            break;
        }
    }
}

fn archived_key(id: &str) -> crate::ui::psycho::boxes::BoxKey {
    let s = shell();
    let h = s.host("demo").unwrap();
    crate::ui::psycho::boxes::BoxKey::of(h, h.find(id).unwrap())
}

/// Archived boxes aren't among the tasks; they sit in a collapsed section at the foot of the
/// Tasks page, with when the server will purge each.
#[test]
fn archived_boxes_wait_in_a_collapsed_section_with_restore_and_purge() {
    let mut s = shell();
    archive(&mut s, &["demo-api", "demo-tests"]);
    s.boxes.set_archived_open(false);
    s.boxes.set_picks(Vec::new());
    s.open_taskboard();
    let a11y = scene(s);
    says(&a11y, &["Archived, 2"]);
    never_says(&a11y, &["Review API pagination", "Purged automatically", "Restore"]);

    let mut s = shell();
    archive(&mut s, &["demo-api", "demo-tests"]);
    s.boxes.set_picks(Vec::new());
    s.boxes.set_archived_open(false);
    apply(&mut s, Action::Boxes { action: BoxesAction::ToggleArchived {} }, None);
    s.open_taskboard();
    let a11y = scene(s);
    says(&a11y, &["Review API pagination", "Investigate integration tests", "Restore", "Purge", "Select all"]);
    says(&a11y, &["Purged automatically in 24 hr."]);
    never_says(&a11y, &["Purge 1"]);
}

#[test]
fn archiving_opens_the_section_but_never_ticks_a_box_for_purge() {
    let mut s = shell();
    assert!(!s.boxes.archived_open());
    // The box just archived is never ticked, but ticks on other boxes (an unrelated archive,
    // say onboarding archiving its own source) are the person's and stay.
    s.boxes.set_picks(vec![BoxRef::new("demo", "demo-tests"), BoxRef::new("demo", "demo-api")]);
    archive(&mut s, &["demo-api"]);
    assert!(s.boxes.archived_open());
    assert_eq!(s.boxes.picks(), vec![BoxRef::new("demo", "demo-tests")], "only the archived task is unticked");
    s.open_taskboard();
    let a11y = scene(s);
    says(&a11y, &["Review API pagination"]);
    never_says(&a11y, &["Purge 1"]);
}

#[test]
fn restore_and_purge_use_the_confirmation_sheet_and_bulk_purge_takes_the_ticked_boxes() {
    let mut s = shell();
    archive(&mut s, &["demo-api", "demo-tests"]);
    s.boxes.set_picks(Vec::new());
    // Restore, then Purge for one row.
    apply(
        &mut s,
        Action::Boxes { action: BoxesAction::Confirm { key: archived_key("demo-api"), action: "unarchive".into() } },
        None,
    );
    let sheet = s.boxes.take_sheet().expect("the Restore sheet");
    assert!(sheet.action == crate::features::boxes::Action::Restore && sheet.targets().len() == 1);
    apply(
        &mut s,
        Action::Boxes { action: BoxesAction::Confirm { key: archived_key("demo-api"), action: "purge".into() } },
        None,
    );
    assert!(s.boxes.take_sheet().unwrap().action == crate::features::boxes::Action::Purge);
    // Nothing ticked: nothing to purge.
    apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
    assert!(s.action_sheet().is_none());
    // Tick both, purge them together; a live box can't be ticked.
    apply(&mut s, Action::Boxes { action: BoxesAction::PickArchived { key: archived_key("demo-api") } }, None);
    apply(&mut s, Action::Boxes { action: BoxesAction::PickArchived { key: archived_key("demo-ui") } }, None);
    assert_eq!(s.boxes.picks().len(), 1);
    apply(&mut s, Action::Boxes { action: BoxesAction::PickAllArchived {} }, None);
    assert_eq!(s.boxes.picks().len(), 2);
    apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
    let sheet = s.boxes.take_sheet().expect("the Purge sheet");
    assert!(sheet.action == crate::features::boxes::Action::Purge && sheet.targets().len() == 2);
    // Select all twice unticks.
    apply(&mut s, Action::Boxes { action: BoxesAction::PickAllArchived {} }, None);
    assert!(s.boxes.picks().is_empty());
}

/// Two computers, archived boxes on both: the Tasks page's section lists them all.
fn two_computers_with_archived_boxes() -> State {
    let mut s = shell();
    let client = std::sync::Arc::new(crate::client::DemoClient::new(false).without_managers());
    s.hosts.add(crate::app::Host::new("lab", "Lab", "demo://lab", true, client));
    s.connect_all();
    for t in 0..8 {
        s.tick(f64::from(t));
    }
    let boxes: Vec<_> = ["demo", "lab"]
        .iter()
        .flat_map(|h| s.host(h).unwrap().boxes().iter().take(2).map(move |b| BoxRef::new(h, &b.id)).collect::<Vec<_>>())
        .collect();
    for b in &boxes {
        s.archive_via_sheet(std::slice::from_ref(b));
    }
    for _ in 0..10 {
        for h in ["demo", "lab"] {
            s.refresh_host(h);
        }
        s.tick(1.0);
        if boxes.iter().all(|b| s.host(&b.host).unwrap().find(&b.id).is_some_and(crate::model::Sandbox::can_purge)) {
            break;
        }
    }
    s.boxes.set_picks(Vec::new());
    s.boxes.set_archived_open(true);
    s
}

/// Select all with archived boxes on two computers used to open nothing: a sheet takes one
/// computer's boxes. It purges the first computer's, keeps the other's ticked and says so.
#[test]
fn purging_picks_across_computers_purges_one_computer_at_a_time_and_says_so() {
    let mut s = two_computers_with_archived_boxes();
    apply(&mut s, Action::Boxes { action: BoxesAction::PickAllArchived {} }, None);
    assert_eq!(s.boxes.picks().len(), 4);
    apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
    let sheet = s.boxes.take_sheet().expect("a Purge sheet opens, not nothing");
    assert!(sheet.action == crate::features::boxes::Action::Purge);
    assert_eq!(sheet.targets().len(), 2);
    assert!(sheet.targets().iter().all(|t| t.id.host == sheet.targets()[0].id.host));
    assert_eq!(s.boxes.picks().len(), 4, "the other computer's tasks stay ticked");
    let (text, warning) = s.notice.clone().expect("it says why only some are purged now");
    assert!(text.contains("Lab") && warning, "{text}");
}

/// Ticks on a computer that is out of scope are out of view: the Purge link and the purge
/// ignore them, and they are still ticked when that computer is shown again.
#[test]
fn purge_acts_only_on_ticks_in_the_computer_in_scope() {
    let mut s = two_computers_with_archived_boxes();
    let archived = |s: &State, host: &str| -> Vec<BoxRef> {
        s.host(host).unwrap().boxes().iter().filter(|b| b.is_archived()).map(|b| BoxRef::new(host, &b.id)).collect()
    };
    // Tick one on Lab, then one on Demo, in that order, with every computer shown.
    let (lab, demo) = (archived(&s, "lab")[0].clone(), archived(&s, "demo")[0].clone());
    s.boxes.set_picks(vec![lab.clone(), demo.clone()]);
    s.set_scope(Some("demo".into()));
    s.open_taskboard();
    let a11y = scene(std::mem::replace(&mut s, shell()));
    says(&a11y, &["Purge 1"]);
    never_says(&a11y, &["on Lab"]);

    let mut s = two_computers_with_archived_boxes();
    s.boxes.set_picks(vec![lab.clone(), demo.clone()]);
    s.set_scope(Some("demo".into()));
    apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
    let sheet = s.boxes.take_sheet().expect("a Purge sheet opens for what is in view");
    assert_eq!(sheet.targets().iter().map(|t| t.id.clone()).collect::<Vec<_>>(), vec![demo.clone()]);
    assert!(s.boxes.picks().contains(&lab), "the hidden tick is kept, not acted on");

    // Only a hidden tick: nothing to purge here, and no sheet opens for the other computer.
    let mut s = two_computers_with_archived_boxes();
    s.boxes.set_picks(vec![lab.clone()]);
    s.set_scope(Some("demo".into()));
    apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
    assert!(s.action_sheet().is_none(), "{:?}", s.action_sheet().map(|a| a.targets().len()));
}

/// Select all (and clear all) only touches what is in view; ticks on another computer stay.
#[test]
fn select_all_in_one_computer_keeps_the_ticks_of_another() {
    let mut s = two_computers_with_archived_boxes();
    let lab =
        s.host("lab").unwrap().boxes().iter().find(|b| b.is_archived()).map(|b| BoxRef::new("lab", &b.id)).unwrap();
    s.boxes.set_picks(vec![lab.clone()]);
    s.set_scope(Some("demo".into()));
    apply(&mut s, Action::Boxes { action: BoxesAction::PickAllArchived {} }, None);
    assert!(s.boxes.picks().contains(&lab), "the hidden tick survives select all");
    assert_eq!(s.boxes.picks().iter().filter(|t| t.host == "demo").count(), 2);
    apply(&mut s, Action::Boxes { action: BoxesAction::PickAllArchived {} }, None);
    assert_eq!(s.boxes.picks(), vec![lab], "clearing what is in view leaves the other one");
}

/// With two computers shown each archived row names its computer, and the link says what it
/// purges next: all of them when they are on one computer, one computer's when they span two.
#[test]
fn archived_rows_name_their_computer_and_the_link_says_what_it_purges_next() {
    let mut s = two_computers_with_archived_boxes();
    apply(&mut s, Action::Boxes { action: BoxesAction::PickAllArchived {} }, None);
    s.open_taskboard();
    let a11y = scene(s);
    says(
        &a11y,
        &[
            "Purge 2 on Demo computer",
            "Purged automatically in 24 hr. · Lab",
            "Purged automatically in 24 hr. · Demo computer",
        ],
    );
    never_says(&a11y, &["Purge 4"]);
    let mut s = two_computers_with_archived_boxes();
    apply(&mut s, Action::Boxes { action: BoxesAction::PickAllArchived {} }, None);
    s.boxes.set_picks(s.boxes.picks().iter().filter(|t| t.host == "lab").cloned().collect());
    s.open_taskboard();
    let a11y = scene(s);
    says(&a11y, &["Purge 2"]);
    never_says(&a11y, &["on Lab"]);
    // One computer in view: no computer in the note.
    let mut one = shell();
    archive(&mut one, &["demo-api"]);
    one.open_taskboard();
    never_says(&scene(one), &["24 hr. ·"]);
}

/// The whole round trip: purge one computer's boxes, then the other's. The run isn't cut short
/// ("The box or connection changed"), purged boxes leave the ticks and the count, and what is
/// left stays ticked for the second round.
#[test]
fn purging_every_archived_box_takes_two_rounds_and_leaves_nothing_ticked() {
    let mut s = two_computers_with_archived_boxes();
    apply(&mut s, Action::Boxes { action: BoxesAction::PickAllArchived {} }, None);
    for round in 0..2 {
        apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
        assert!(s.action_sheet().is_some(), "round {round} opens a sheet");
        *s.boxes.sheet_input().unwrap() = rune::TextEdit::new("DELETE");
        s.submit_action_sheet();
        for _ in 0..20 {
            s.tick(1.0);
            if s.action_sheet().is_none() {
                break;
            }
        }
        let sheet = s.action_sheet();
        assert!(
            sheet.is_none(),
            "round {round}: the sheet closes with nothing failed: {:?}",
            sheet.and_then(|d| d.summary.as_ref().map(|m| &m.failures))
        );
        for h in ["demo", "lab"] {
            s.refresh_host(h);
        }
        s.tick(1.0);
    }
    let left = s.scoped_hosts().flat_map(|h| h.boxes().iter()).filter(|b| b.is_archived()).count();
    assert_eq!(left, 0, "every archived task is purged");
    assert!(s.boxes.picks().is_empty(), "{:?}", s.boxes.picks());
}

/// A pick that can't be purged yet doesn't stop the others, and when none can go the page
/// says so instead of doing nothing; an open sheet is named too.
#[test]
fn purge_picked_never_does_nothing_silently() {
    let mut s = two_computers_with_archived_boxes();
    apply(&mut s, Action::Boxes { action: BoxesAction::PickAllArchived {} }, None);
    let demo: Vec<BoxRef> = s.boxes.picks().iter().filter(|t| t.host == "demo").cloned().collect();
    // One of the first computer's boxes is still busy.
    s.boxes.put_pending(&demo[0].clone(), "start");
    apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
    let sheet = s.boxes.take_sheet().expect("the other task still purges");
    assert_eq!(sheet.targets().len(), 1);
    let (text, _) = s.notice.take().expect("and the busy one is explained");
    assert!(text.contains("can’t be purged yet"), "{text}");
    // Both of them busy: the next computer goes instead of nothing happening.
    s.boxes.put_pending(&demo[1].clone(), "start");
    apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
    let sheet = s.boxes.take_sheet().expect("the next computer's tasks purge");
    assert!(sheet.targets().iter().all(|t| t.id.host == "lab"));
    // Only busy boxes are ticked: a message, no sheet.
    s.boxes.set_picks(demo);
    apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
    assert!(s.action_sheet().is_none());
    assert!(s.notice.take().is_some_and(|(t, bad)| bad && t.contains("can’t be purged yet")));
    // Another sheet is open: it is named.
    let lab: Vec<BoxRef> =
        s.host("lab").unwrap().boxes().iter().filter(|b| b.is_archived()).map(|b| BoxRef::new("lab", &b.id)).collect();
    s.boxes.set_picks(lab);
    apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
    assert!(s.action_sheet().is_some());
    apply(&mut s, Action::Boxes { action: BoxesAction::PurgePicked {} }, None);
    assert!(s.notice.take().is_some_and(|(t, _)| t.contains("open first")));
}

#[test]
fn the_purge_note_counts_down_the_servers_day() {
    use crate::ui::psycho::archived::purge_note;
    assert_eq!(purge_note(None, 0), "Purged automatically 24 hours after it was archived.");
    assert_eq!(purge_note(Some(0), 3_600), "Purged automatically in 23 hr.");
    assert_eq!(purge_note(Some(0), 86_400 - 600), "Purged automatically in 10 min.");
    assert_eq!(purge_note(Some(0), 86_400 - 30), "Purged automatically in under a minute.");
    assert_eq!(purge_note(Some(0), 90_000), "Purged automatically soon.");
}

/// Archive is in the ⋯ menu and a row's context menu (both are the box menu) for a box
/// that isn't archived; an archived one offers Restore and Purge instead.
#[test]
fn the_box_menu_offers_archive_then_restore_and_purge() {
    use crate::features::boxes::Action as A;
    let mut s = shell();
    let live = s.host("demo").unwrap().find("demo-api").unwrap().clone();
    assert!(A::Archive.available(&live) && !A::Purge.available(&live) && !A::Restore.available(&live));
    archive(&mut s, &["demo-api"]);
    let gone = s.host("demo").unwrap().find("demo-api").unwrap().clone();
    assert!(!A::Archive.available(&gone) && A::Purge.available(&gone) && A::Restore.available(&gone));
}
