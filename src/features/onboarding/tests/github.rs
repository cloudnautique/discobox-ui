use super::*;
use crate::features::github::GithubMsg;
use crate::jobs::{Scope, Scoped};

/// A secrets read or a discard that finishes after the conversation moved to another computer
/// (or another attempt) must not change what is on screen now.
#[test]
fn a_late_github_secret_answer_from_another_computer_is_dropped() {
    let mut s = two_computers();
    let on_demo = BoxRef::new("demo", "demo-ui");
    let on_lab = BoxRef::new("lab", "demo-ui");
    s.set_onboarding_agent(&on_demo);
    let (demo_gen, first) = (s.hosts[0].generation(), s.github.attempt());
    s.set_onboarding_agent(&on_lab);
    let now = s.github.attempt();
    let lab_gen = s.hosts[1].generation();
    let mine = vec![("lab-secret".to_owned(), "github-lab".to_owned())];

    // Demo's read lands after the switch: right connection for demo, wrong conversation.
    s.apply(
        crate::app::Msg::Github(GithubMsg::Secrets(Scoped {
            scope: Scope::new("demo", demo_gen),
            attempt: first,
            value: vec![("demo-secret".into(), "github-demo".into())],
        })),
        0.0,
    );
    assert!(s.github.secrets().is_empty(), "the other computer's credentials are not offered");
    // Even stamped with the current attempt, a reply from a computer that isn't the target is dropped.
    s.apply(
        crate::app::Msg::Github(GithubMsg::Secrets(Scoped {
            scope: Scope::new("demo", demo_gen),
            attempt: now,
            value: vec![("demo-secret".into(), "github-demo".into())],
        })),
        0.0,
    );
    assert!(s.github.secrets().is_empty());
    s.apply(
        crate::app::Msg::Github(GithubMsg::Secrets(Scoped {
            scope: Scope::new("lab", lab_gen),
            attempt: now,
            value: mine.clone(),
        })),
        0.0,
    );
    assert_eq!(s.github.secrets(), mine, "the target's own answer lands");

    // A discard for the old conversation doesn't clear this one's saved-token state.
    s.github.set_made(Some(("m".into(), "github-x".into())), None);
    s.github.set_discarding(true);
    s.apply(
        crate::app::Msg::Github(GithubMsg::Discarded(Scoped {
            scope: Scope::new("demo", demo_gen),
            attempt: first,
            value: Ok(()),
        })),
        0.0,
    );
    assert!(s.github.made().is_some() && s.github.discarding());
    s.apply(
        crate::app::Msg::Github(GithubMsg::Discarded(Scoped {
            scope: Scope::new("lab", lab_gen),
            attempt: now,
            value: Ok(()),
        })),
        0.0,
    );
    assert!(s.github.made().is_none());
}

/// A saved secret was routed for the first proposal; a changed one needs its own, so a retry
/// doesn't bind a secret whose reach differs from what the card says.
#[test]
fn a_secret_made_for_an_earlier_proposal_is_replaced_not_reused() {
    use crate::features::github::access::Plan;
    use crate::features::github::{Choice, Reach};
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.set_onboarding_agent(&BoxRef::new("demo", "demo-api"));
    let first = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap();
    let wider = Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["a/b","a/c"],"job":"j","ready":true}"#).unwrap();
    s.apply_proposal(reply(&s, Some(first.clone())));
    s.github.set_choice(Choice::Paste);
    s.github.set_made(Some(("sec_1".into(), "github-a-b".into())), Some(Reach::of(&first)));
    assert!(
        matches!(s.github.plan(s.proposal_reach().as_ref()), Some(Plan::Secret(id, _)) if id == "sec_1"),
        "unchanged: reused"
    );
    // The same proposal read again changes nothing.
    s.apply_proposal(reply(&s, Some(first)));
    assert!(s.github.made().is_some());
    // A changed one retires it: a token is wanted again, and it replaces the old secret.
    s.apply_proposal(reply(&s, Some(wider)));
    assert!(s.github.made().is_none(), "not reused");
    assert!(s.github.needs_token(), "a token is asked for again");
    s.github.set_token("ghp_new");
    assert!(matches!(s.github.plan(s.proposal_reach().as_ref()), Some(Plan::Replace(old, _)) if old == ["sec_1"]));
}

/// Replacing a retired token's secret deletes the old one first. When that delete fails the old
/// secret is still on the server, so it stays on record and the person is told.
#[test]
fn a_replaced_secret_that_could_not_be_deleted_is_kept_and_reported() {
    use crate::features::github::Choice;
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    let a = BoxRef::new("demo", &s.hosts[0].boxes().iter().find(|b| !b.is_archived()).unwrap().id);
    s.set_onboarding_agent(&a);
    let p = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap();
    s.apply_proposal(reply_for(&s, a.clone(), s.onboarding.attempt, Some(p.clone())));
    s.github.set_choice(Choice::Paste);
    s.github.set_stale(vec![("sec_old".into(), "github-a-b".into())]);
    let source = s.onboarding_source().unwrap();
    s.onboarding.creating = true;
    s.apply_manager_created(crate::features::onboarding::CreatedReply {
        host: "demo".into(),
        generation: s.hosts[0].generation(),
        server: s.hosts[0].server_key(),
        project: s.hosts[0].project_id().unwrap().to_owned(),
        source,
        tags: crate::features::onboarding::manager_tags(&p),
        proposal: p,
        staged: None,
        made: Some(("sec_new".into(), "github-a-b-2".into())),
        left_behind: vec![("sec_old".into(), "The server is busy.".into())],
        result: Err(crate::client::ClientError::new("the pool is busy")),
    });
    let g = &s.github;
    assert_eq!(
        g.stale().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["sec_old"],
        "still on record for a retry"
    );
    let why = g.discard_error().expect("and it says so").to_owned();
    assert!(why.contains("github-a-b") && why.contains("still on the server"), "{why}");
    // Retiring the new secret later (the proposal changes) must not drop the earlier one.
    let narrow = Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["a/b","a/c"],"job":"j","ready":true}"#).unwrap();
    s.apply_proposal(reply_for(&s, a.clone(), s.onboarding.attempt, Some(narrow)));
    let ids: Vec<_> = s.github.stale().iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["sec_old", "sec_new"], "both are kept for replacement");
}

/// A create that fails after saving its secret, answered after a narrower proposal was read,
/// must not put its older, wider secret back where the next click would bind it.
#[test]
fn a_failed_creates_late_secret_is_never_bound_to_a_changed_proposal() {
    use crate::features::github::Choice;
    use crate::features::github::access::Plan;
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    let a = BoxRef::new("demo", &s.hosts[0].boxes().iter().find(|b| !b.is_archived()).unwrap().id);
    s.set_onboarding_agent(&a);
    let wide = Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["a/b","a/c"],"job":"j","ready":true}"#).unwrap();
    let narrow = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap();
    s.apply_proposal(reply_for(&s, a.clone(), s.onboarding.attempt, Some(wide.clone())));
    s.github.set_choice(Choice::Paste);
    let source = s.onboarding_source().unwrap();
    s.onboarding.creating = true;
    // The narrower proposal is read while the create for the wide one is in flight.
    s.apply_proposal(reply_for(&s, a.clone(), s.onboarding.attempt, Some(narrow)));
    s.apply_manager_created(crate::features::onboarding::CreatedReply {
        host: "demo".into(),
        generation: s.hosts[0].generation(),
        server: s.hosts[0].server_key(),
        project: s.hosts[0].project_id().unwrap().to_owned(),
        source,
        tags: crate::features::onboarding::manager_tags(&wide),
        proposal: wide,
        staged: None,
        made: Some(("sec_wide".into(), "github-a-b".into())),
        left_behind: Vec::new(),
        result: Err(crate::client::ClientError::new("the pool is busy")),
    });
    let g = &s.github;
    assert!(g.made().is_none(), "the wide secret is not installed for reuse");
    assert_eq!(g.stale().first().map(|(id, _)| id.as_str()), Some("sec_wide"), "it is set aside for replacement");
    assert!(s.github.needs_token(), "a token is asked for again");
    s.github.set_token("ghp_new");
    assert!(matches!(s.github.plan(s.proposal_reach().as_ref()), Some(Plan::Replace(old, _)) if old == ["sec_wide"]));
    // And a secret that did get in with another reach is not bound either.
    s.github.set_made(
        Some(("sec_x".into(), "github-a-b".into())),
        Some(crate::features::github::Reach::of(
            &Proposal::parse(r#"{"name":"m","repo":"z/z","job":"j","ready":true}"#).unwrap(),
        )),
    );
    assert!(!matches!(s.github.plan(s.proposal_reach().as_ref()), Some(Plan::Secret(..))), "not bound");
}

/// N6: a secret made from a pasted token that nothing will use any more stays in Credentials, so
/// switching away from pasting, or leaving the conversation, says so instead of leaving it unseen.
#[test]
fn a_retired_secret_is_listed_when_the_choice_switches_or_the_conversation_ends() {
    use crate::features::github::{Choice, GithubAction, Reach};
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.set_onboarding_agent(&BoxRef::new("demo", "demo-api"));
    let first = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap();
    let wider = Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["a/b","a/c"],"job":"j","ready":true}"#).unwrap();
    s.apply_proposal(reply(&s, Some(first.clone())));
    s.github.set_choice(Choice::Paste);
    s.github.set_made(Some(("sec_1".into(), "github-a-b".into())), Some(Reach::of(&first)));
    s.apply_proposal(reply(&s, Some(wider))); // retires it: now stale
    assert!(s.notice.is_none());
    // Switching to "no GitHub" tells the person where the secret is.
    s.act_github(GithubAction::Choose { choice: "none".into() });
    let (note, is_error) = s.notice.take().expect("it says so");
    assert!(is_error && note.contains("github-a-b") && note.contains("still in Credentials"), "{note}");
    // Switching between other choices says nothing more.
    s.act_github(GithubAction::Choose { choice: "paste".into() });
    assert!(s.notice.is_none());
    // Leaving for another conversation lists it too, once.
    s.set_onboarding_agent(&BoxRef::new("demo", "demo-other"));
    let (note, _) = s.notice.take().expect("leaving says so");
    assert!(note.contains("github-a-b"), "{note}");
}

/// cc2:M4, cx2:t44. A reconnect while a secrets read or a discard is in flight doesn't leave the
/// step wedged: the read is asked again, and a discard the server did is recorded.
#[test]
fn a_reconnect_mid_read_or_discard_leaves_nothing_wedged() {
    let mut s = two_computers();
    let on_demo = BoxRef::new("demo", "demo-ui");
    s.set_onboarding_agent(&on_demo);
    let (generation, attempt) = (s.hosts[0].generation(), s.github.attempt());
    s.github.set_secrets(Vec::new(), true);
    s.github.set_made(Some(("m".into(), "github-x".into())), None);
    s.github.set_discarding(true);
    *s.hosts[0].generation_mut() += 1;
    s.apply(
        crate::app::Msg::Github(GithubMsg::Secrets(Scoped {
            scope: Scope::new("demo", generation),
            attempt,
            value: vec![("old".into(), "github-old".into())],
        })),
        0.0,
    );
    assert!(s.github.secrets().is_empty(), "the old connection's list isn't shown");
    assert!(!s.github.secrets_read(), "but the list is read again on this connection");
    s.apply(
        crate::app::Msg::Github(GithubMsg::Discarded(Scoped {
            scope: Scope::new("demo", generation),
            attempt,
            value: Ok(()),
        })),
        0.0,
    );
    assert!(!s.github.discarding(), "Discard isn't stuck on");
    assert!(s.github.made().is_none(), "the secret the server deleted is not still shown");
}
