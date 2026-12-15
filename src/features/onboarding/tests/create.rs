use super::*;

#[test]
fn a_create_failure_goes_when_the_proposal_changes_and_stays_when_it_does_not() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.set_onboarding_agent(&BoxRef::new("demo", "demo-api"));
    let a = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap();
    let c = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"other","ready":true}"#).unwrap();
    s.apply_proposal(reply(&s, Some(a.clone())));
    s.onboarding.create_error = Some("Couldn’t create the manager.".into());
    // Read again, nothing new (half written file, or the same proposal): the error stays.
    s.apply_proposal(reply(&s, None));
    s.apply_proposal(reply(&s, Some(a.clone())));
    assert!(s.onboarding.create_error.is_some());
    // The agent rewrote the proposal: the old failure isn't about this one.
    s.apply_proposal(reply(&s, Some(c)));
    assert!(s.onboarding.create_error.is_none());
}

/// *Create it* that finishes after the conversation moved on leaves that conversation's
/// Getting started box alone, keeps its edited files, and says what was made.
#[test]
fn a_create_that_finishes_after_you_left_keeps_the_source_and_the_files() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    let live: Vec<_> = s.hosts[0].boxes().iter().filter(|b| !b.is_archived()).map(|b| b.id.clone()).collect();
    let (a, b) = (BoxRef::new("demo", &live[0]), BoxRef::new("demo", &live[1]));
    s.set_onboarding_agent(&a);
    let source = s.onboarding_source().unwrap();
    s.onboarding.creating = true;
    s.set_onboarding_agent(&b);
    s.apply_proposal(reply_for(&s, b.clone(), s.onboarding.attempt, Some(ready())));
    let selected = s.selection.selected().cloned();
    let page = s.shell.page();

    let p = ready();
    let dir = crate::features::onboarding::stage_dir().unwrap();
    std::fs::write(dir.path().join("x.md"), "edited").unwrap();
    let staged = crate::features::onboarding::Staged::new(dir, vec!["x.md".into()]);
    let folder = staged.path().to_path_buf();
    let mut made = s.hosts[0].boxes()[0].clone();
    made.id = "demo-new-manager".into();
    made.meta = Some(crate::model::Metadata {
        name: Some(p.name.clone()),
        tags: Some(crate::features::onboarding::manager_tags(&p)),
        ..Default::default()
    });
    s.apply_manager_created(crate::features::onboarding::CreatedReply {
        host: "demo".into(),
        generation: s.hosts[0].generation(),
        server: s.hosts[0].server_key(),
        project: s.hosts[0].project_id().unwrap().to_owned(),
        source,
        tags: crate::features::onboarding::manager_tags(&p),
        proposal: p,
        staged: Some(staged),
        made: Some(("sec_x".into(), "github-a-b".into())),
        left_behind: Vec::new(),
        result: Ok(made),
    });

    assert!(
        !s.boxes.pending().iter().any(|(_, act)| act == "archive"),
        "nothing is archived: the source may hold the only copy of the edits: {:?}",
        s.boxes.pending()
    );
    // Whatever is on screen, this desktop made it: approval cards may trust it (L9).
    let address = s.hosts[0].server_key();
    assert!(s.ledger.has(&address, "demo-new-manager", crate::ledger::Purpose::Manager));
    let (note, _) = s.notice.clone().expect("it says what was made");
    assert!(note.contains("The manager m was made") && note.contains("github-a-b"), "{note}");
    assert!(note.contains(&folder.display().to_string()), "and where the files are: {note}");
    assert!(folder.join("x.md").exists(), "the files were kept, not removed with the reply");
    let _ = std::fs::remove_dir_all(&folder);
    let _ = a;
    let o = &s.onboarding;
    assert!(o.created.is_none() && o.proposal.is_some(), "the current conversation is untouched");
    assert_eq!(
        (s.selection.selected().cloned(), s.shell.page()),
        (selected, page),
        "and the screen stays where it was"
    );
}

/// The Getting started box holds the only copy of the agent's edits until they are in the
/// manager: a current create archives it only once the upload is confirmed, never before, and
/// a failed or abandoned upload keeps both the box and the folder.
#[test]
fn the_source_is_archived_only_after_its_edited_files_are_in_the_manager() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    let live: Vec<_> = s.hosts[0].boxes().iter().filter(|b| !b.is_archived()).map(|b| b.id.clone()).collect();
    let (agent, other) = (BoxRef::new("demo", &live[0]), BoxRef::new("demo", &live[1]));
    // This desktop made the Getting started box: only then is it archived unasked.
    let address = s.hosts[0].server_key();
    s.ledger.record(&address, &agent.id, crate::ledger::Purpose::Onboarding);
    s.set_onboarding_agent(&agent);
    s.apply_proposal(reply_for(&s, agent.clone(), s.onboarding.attempt, Some(ready())));
    let source = s.onboarding_source().unwrap();
    s.onboarding.creating = true;
    let p = ready();
    let dir = crate::features::onboarding::stage_dir().unwrap();
    std::fs::write(dir.path().join("x.md"), "edited").unwrap();
    let staged = crate::features::onboarding::Staged::new(dir, vec!["x.md".into()]);
    let folder = staged.path().to_path_buf();
    let mut made = s.hosts[0].boxes()[0].clone();
    made.id = other.id.clone();
    made.meta = Some(crate::model::Metadata {
        name: Some(p.name.clone()),
        tags: Some(crate::features::onboarding::manager_tags(&p)),
        ..Default::default()
    });
    s.apply_manager_created(crate::features::onboarding::CreatedReply {
        host: "demo".into(),
        generation: s.hosts[0].generation(),
        server: s.hosts[0].server_key(),
        project: s.hosts[0].project_id().unwrap().to_owned(),
        source,
        tags: crate::features::onboarding::manager_tags(&p),
        proposal: p,
        staged: Some(staged.clone()),
        made: None,
        left_behind: Vec::new(),
        result: Ok(made),
    });
    assert!(!s.boxes.pending().iter().any(|(_, a)| a == "archive"), "not archived before the upload");
    assert!(s.onboarding.pending_archive.is_some());
    // The upload's answer comes over a connection that has since been replaced: still taken.
    s.onboarding.copying = true;
    let attempt = s.onboarding.attempt;
    s.apply_onboarding_files(crate::features::onboarding::FilesReply {
        host: "demo".into(),
        generation: s.hosts[0].generation() + 7,
        manager: other.clone(),
        attempt,
        staged: staged.clone(),
        result: Ok(1),
    });
    assert!(!s.onboarding.copying, "settled");
    assert!(s.boxes.pending().iter().any(|(b, a)| a == "archive" && *b == agent), "now it is archived");
    let _ = std::fs::remove_dir_all(&folder);
}

/// Leaving a conversation while its manager is still being made must not delete the folder of
/// the agent's edited files.
#[test]
fn leaving_while_the_manager_starts_keeps_the_edited_files() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    let live: Vec<_> = s.hosts[0].boxes().iter().filter(|b| !b.is_archived()).map(|b| b.id.clone()).collect();
    let (a, b) = (BoxRef::new("demo", &live[0]), BoxRef::new("demo", &live[1]));
    s.set_onboarding_agent(&a);
    let dir = crate::features::onboarding::stage_dir().unwrap();
    std::fs::write(dir.path().join("x.md"), "edited").unwrap();
    let staged = crate::features::onboarding::Staged::new(dir, vec!["x.md".into()]);
    let folder = staged.path().to_path_buf();
    s.onboarding.staged = Some(staged);
    s.onboarding.creating = true; // the manager's box exists and is being named
    s.set_onboarding_agent(&b);
    assert!(folder.join("x.md").exists(), "the folder survives the switch");
    let note = s.notice.as_ref().map(|n| n.0.clone()).unwrap_or_default();
    assert!(note.contains(&folder.display().to_string()), "and the person is told where: {note}");
    let _ = std::fs::remove_dir_all(&folder);
}

/// cc2:M6. The upload's failure for a computer that has since been removed still ends `copying`
/// and says where the edited files were saved.
#[test]
fn a_failed_upload_for_a_removed_computer_still_settles_and_points_to_the_files() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    let live: Vec<_> = s.hosts[0].boxes().iter().filter(|b| !b.is_archived()).map(|b| b.id.clone()).collect();
    let agent = BoxRef::new("demo", &live[0]);
    s.set_onboarding_agent(&agent);
    let dir = crate::features::onboarding::stage_dir().unwrap();
    std::fs::write(dir.path().join("x.md"), "edited").unwrap();
    let staged = crate::features::onboarding::Staged::new(dir, vec!["x.md".into()]);
    let folder = staged.path().to_path_buf();
    s.onboarding.copying = true;
    s.onboarding.staged = Some(staged.clone());
    let attempt = s.onboarding.attempt;
    s.apply_onboarding_files(crate::features::onboarding::FilesReply {
        host: "gone".into(),
        generation: 1,
        manager: BoxRef::new("gone", "m"),
        attempt,
        staged,
        result: Err(crate::client::ClientError::new("no route")),
    });
    assert!(!s.onboarding.copying, "settled");
    let note = s.onboarding.files_note().clone().unwrap_or_default();
    assert!(note.contains(&folder.display().to_string()), "{note}");
    let _ = std::fs::remove_dir_all(&folder);
}
