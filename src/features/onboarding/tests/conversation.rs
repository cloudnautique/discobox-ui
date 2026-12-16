use super::*;

/// Start confirmed a computer and a harness: a refusal that makes the app try the old way
/// retries on those, not on whatever step 1 shows by then; and a box that finishes after the
/// person picked another computer doesn't take their choice or the screen.
#[test]
fn start_keeps_the_computer_that_was_confirmed() {
    let mut s = two_computers();
    for host in ["demo", "lab"] {
        s.mark_check_passed(host, "demo-harness");
    }
    // Started on demo; meanwhile the person picks lab.
    let refused = crate::client::ClientError::new("discoboxApi: not allowed for this caller");
    let started = started_on(&mut s, "demo", Err(refused));
    s.choose_onboarding_computer("lab");
    s.apply_onboarding(started);
    for t in 0..4 {
        s.tick(f64::from(t));
    }
    assert_eq!((tagged_boxes(&s, "demo"), tagged_boxes(&s, "lab")), (1, 0), "the retry stayed on demo");
    // And that box, finishing for the computer they left, doesn't move their choice.
    assert_eq!(s.prefs.shell_onboarding_computer.as_deref(), Some("lab"));
    assert!(s.onboarding.agent.is_none(), "nor the conversation");

    // A computer picked while its harnesses are still loading is not swapped for another's.
    let mut s = two_computers();
    s.mark_check_passed("demo", "demo-harness");
    s.choose_onboarding_computer("lab");
    s.harness.forget_configs("lab");
    assert!(s.onboarding_harness().is_none(), "lab's harnesses aren't read yet: nothing from demo is offered");
}

/// The remembered computer is offline, so Start was offered and made on the connected one: its
/// success opens the box it made. Only a choice made since the Start moves it aside.
#[test]
fn a_start_on_the_fallback_computer_opens_its_box() {
    let mut s = two_computers();
    s.mark_check_passed("demo", "demo-harness");
    // The remembered computer isn't the one the person is looking at, and nothing was picked.
    s.prefs.shell_onboarding_computer = Some("lab".into());
    let made = s.host("demo").unwrap().boxes()[0].clone();
    let reply = started_on(&mut s, "demo", Ok(made.clone()));
    s.apply_onboarding(reply);
    assert_eq!(s.onboarding.agent, Some(BoxRef::new("demo", &made.id)), "its task is the conversation");
    let address = s.host("demo").unwrap().server_key();
    assert!(s.ledger.has(&address, &made.id, crate::ledger::Purpose::Onboarding), "recorded as this desktop's");
    assert!(
        matches!(s.shell.page(), crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Agent)),
        "and it is showing: {:?}",
        s.shell.page()
    );
    // A pick made after the Start began leaves it where it is.
    let mut s = two_computers();
    s.mark_check_passed("demo", "demo-harness");
    let reply = started_on(&mut s, "demo", Ok(made));
    s.choose_onboarding_computer("lab");
    s.apply_onboarding(reply);
    assert!(s.onboarding.agent.is_none(), "not taken over");
}

/// One manager's upload answering after the conversation moved on is not the next one's: it
/// leaves the staged files and the copying flag of the conversation on screen alone, and when
/// it failed its files are kept.
#[test]
fn an_upload_for_a_conversation_that_was_left_touches_nothing_of_this_one() {
    let (a, b) = (BoxRef::new("demo", "demo-api"), BoxRef::new("demo", "demo-ui"));
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.set_onboarding_agent(&a);
    let first = s.onboarding.attempt;
    s.set_onboarding_agent(&b);
    // B's own manager is made and its files wait to be copied.
    let mine = crate::features::onboarding::Staged::new(
        crate::features::onboarding::stage_dir().unwrap(),
        vec!["m.md".into()],
    );
    s.onboarding.staged = Some(mine.clone());
    s.onboarding.copying = true;
    // A's upload fails after the switch.
    let theirs_dir = crate::features::onboarding::stage_dir().unwrap();
    std::fs::write(theirs_dir.path().join("t.md"), "x").unwrap();
    let theirs = crate::features::onboarding::Staged::new(theirs_dir, vec!["t.md".into()]);
    let theirs_path = theirs.path().to_path_buf();
    s.apply_onboarding_files(crate::features::onboarding::FilesReply {
        host: "demo".into(),
        generation: s.hosts[0].generation(),
        manager: BoxRef::new("demo", "demo-manager"),
        attempt: first,
        staged: theirs.clone(),
        result: Err(crate::client::ClientError::new("no room")),
    });
    drop(theirs);
    assert_eq!(s.onboarding.staged.as_ref(), Some(&mine), "this conversation's files are not consumed");
    assert!(s.onboarding.copying, "and its upload is still its own");
    assert!(s.onboarding.files_note.is_none(), "no result of theirs is shown against it");
    assert!(theirs_path.join("t.md").exists(), "their files are kept");
    assert!(s.notice.as_ref().is_some_and(|(n, _)| n.contains(&theirs_path.display().to_string())));
    let _ = std::fs::remove_dir_all(theirs_path);
}

/// A reconnect while a proposal read is in flight drops that read's reply; the marker for it
/// must go too, or polling stops for good (in this conversation and the next).
#[test]
fn a_reconnect_during_a_proposal_read_does_not_stop_proposal_polling() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    let id = s.hosts[0].boxes().iter().find(|b| b.has_running_runtime()).expect("a running task").id.clone();
    let agent = BoxRef::new("demo", &id);
    s.set_onboarding_agent(&agent);
    let (generation, attempt) = (s.hosts[0].generation(), s.onboarding.attempt);
    // A read is in flight on this connection...
    s.onboarding.proposal_reading = Some((agent.clone(), generation, attempt));
    // ...and the computer reconnects before it answers.
    *s.hosts[0].generation_mut() += 1;
    s.apply_proposal(reply_for(&s, agent.clone(), attempt, None).with_generation(generation));
    assert_eq!(s.hosts[0].generation(), generation + 1);
    // Its reply is dropped as stale, yet polling goes on: the next tick reads again.
    s.now = 1_000.0;
    s.tick_onboarding();
    let reading = s.onboarding.proposal_reading.clone();
    assert_eq!(reading, Some((agent, generation + 1, attempt)), "a read on the new connection started: {reading:?}");
    // Even if its reply never comes at all, the marker of a read on an ended connection goes.
    let agent = s.onboarding.agent.clone().unwrap();
    s.onboarding.proposal_reading = Some((agent.clone(), generation, attempt));
    s.onboarding.proposal_next = 0.0;
    s.now = 2_000.0;
    s.tick_onboarding();
    assert_eq!(s.onboarding.proposal_reading, Some((agent, generation + 1, attempt)));
}

/// A proposal read on one box, then the conversation moves to another: nothing of the first
/// is kept, and its late answer is not the second's.
#[test]
fn a_proposal_belongs_to_the_box_it_was_read_from() {
    let (a, b) = (BoxRef::new("demo", "demo-api"), BoxRef::new("demo", "demo-ui"));
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.set_onboarding_agent(&a);
    let first = s.onboarding.attempt;
    s.apply_proposal(reply_for(&s, a.clone(), first, Some(ready())));
    s.onboarding.sheet = true;
    s.onboarding.sheet_seen = Some("x".into());
    s.github.set_token("pasted");
    assert!(s.onboarding.proposal.is_some());

    s.set_onboarding_agent(&b);
    let o = &s.onboarding;
    assert!(o.proposal.is_none() && !o.sheet && o.sheet_seen.is_none(), "the proposal doesn't cross");
    assert!(s.github.token().text.is_empty(), "nor does a pasted token");
    assert_ne!(o.attempt, first);

    // A read that was in flight for the first box lands after the switch.
    s.apply_proposal(reply_for(&s, a.clone(), first, Some(ready())));
    assert!(s.onboarding.proposal.is_none(), "a late answer for the old attempt is dropped");
    // The same box asked again under the old attempt number is dropped too.
    s.apply_proposal(reply_for(&s, b.clone(), first, Some(ready())));
    assert!(s.onboarding.proposal.is_none());
    let now = s.onboarding.attempt;
    s.apply_proposal(reply_for(&s, b.clone(), now, Some(ready())));
    assert!(s.onboarding.proposal.is_some(), "the current conversation's answer lands");
}

/// N7: `starting` is cleared only by the reply of the start that set it. A late answer from an
/// earlier one (here, for another computer) must not let a second Getting started begin while
/// the current one is still being made.
#[test]
fn a_late_start_reply_does_not_clear_the_start_in_flight() {
    let mut s = two_computers();
    s.mark_check_passed("demo", "demo-harness");
    let late = started_on(&mut s, "lab", Err(crate::client::ClientError::new("HTTP 503: no pool")));
    // A newer start is now the one in flight.
    let current = s.onboarding.starts.begin();
    s.onboarding.starting = Some(current);
    s.apply_onboarding(late);
    assert!(s.onboarding.starting(), "the late reply left the current start alone");
    let mine = Reply { start: current, ..started_on_stub(&s) };
    s.apply_onboarding(mine);
    assert!(!s.onboarding.starting(), "its own reply clears it");
}
