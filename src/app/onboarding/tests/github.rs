use super::*;

/// A secrets read or a discard that finishes after the conversation moved to another computer
/// (or another attempt) must not change what is on screen now.
#[test]
fn a_late_github_secret_answer_from_another_computer_is_dropped() {
    let mut s = two_computers();
    let on_demo = BoxRef::new("demo", "demo-ui");
    let on_lab = BoxRef::new("lab", "demo-ui");
    s.set_onboarding_agent(&on_demo);
    let (demo_gen, first) = (s.hosts[0].generation, s.shell.onboarding.attempt);
    s.set_onboarding_agent(&on_lab);
    let now = s.shell.onboarding.attempt;
    let lab_gen = s.hosts[1].generation;
    let mine = vec![("lab-secret".to_owned(), "github-lab".to_owned())];

    // Demo's read lands after the switch: right connection for demo, wrong conversation.
    s.apply(
        crate::app::Msg::Host(
            crate::jobs::Scope::new("demo", demo_gen),
            crate::app::HostMsg::GithubSecrets {
                attempt: first,
                secrets: vec![("demo-secret".into(), "github-demo".into())],
            },
        ),
        0.0,
    );
    assert!(s.shell.onboarding.github.secrets.is_empty(), "the other computer's credentials are not offered");
    // Even stamped with the current attempt, a reply from a computer that isn't the target is dropped.
    s.apply(
        crate::app::Msg::Host(
            crate::jobs::Scope::new("demo", demo_gen),
            crate::app::HostMsg::GithubSecrets {
                attempt: now,
                secrets: vec![("demo-secret".into(), "github-demo".into())],
            },
        ),
        0.0,
    );
    assert!(s.shell.onboarding.github.secrets.is_empty());
    s.apply(
        crate::app::Msg::Host(
            crate::jobs::Scope::new("lab", lab_gen),
            crate::app::HostMsg::GithubSecrets { attempt: now, secrets: mine.clone() },
        ),
        0.0,
    );
    assert_eq!(s.shell.onboarding.github.secrets, mine, "the target's own answer lands");

    // A discard for the old conversation doesn't clear this one's saved-token state.
    s.shell.onboarding.github.made = Some(("m".into(), "github-x".into()));
    s.shell.onboarding.github.discarding = true;
    s.apply(
        crate::app::Msg::Host(
            crate::jobs::Scope::new("demo", demo_gen),
            crate::app::HostMsg::GithubDiscarded { attempt: first, result: Ok(()) },
        ),
        0.0,
    );
    assert!(s.shell.onboarding.github.made.is_some() && s.shell.onboarding.github.discarding);
    s.apply(
        crate::app::Msg::Host(
            crate::jobs::Scope::new("lab", lab_gen),
            crate::app::HostMsg::GithubDiscarded { attempt: now, result: Ok(()) },
        ),
        0.0,
    );
    assert!(s.shell.onboarding.github.made.is_none());
}

/// A saved secret was routed for the first proposal; a changed one needs its own, so a retry
/// doesn't bind a secret whose reach differs from what the card says.
#[test]
fn a_secret_made_for_an_earlier_proposal_is_replaced_not_reused() {
    use crate::app::github_access::{Choice, Plan, Reach};
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.set_onboarding_agent(&BoxRef::new("demo", "demo-api"));
    let first = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap();
    let wider = Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["a/b","a/c"],"job":"j","ready":true}"#).unwrap();
    s.apply_proposal(reply(&s, Some(first.clone())));
    let g = &mut s.shell.onboarding.github;
    g.choice = Choice::Paste;
    g.made = Some(("sec_1".into(), "github-a-b".into()));
    g.made_for = Some(Reach::of(&first));
    assert!(matches!(s.github_plan(), Some(Plan::Secret(id, _)) if id == "sec_1"), "unchanged: reused");
    // The same proposal read again changes nothing.
    s.apply_proposal(reply(&s, Some(first)));
    assert!(s.shell.onboarding.github.made.is_some());
    // A changed one retires it: a token is wanted again, and it replaces the old secret.
    s.apply_proposal(reply(&s, Some(wider)));
    assert!(s.shell.onboarding.github.made.is_none(), "not reused");
    assert!(s.github_needs_token(), "a token is asked for again");
    s.shell.onboarding.github.token.replace_text("ghp_new");
    assert!(matches!(s.github_plan(), Some(Plan::Replace(old, _)) if old == ["sec_1"]));
}

/// Replacing a retired token's secret deletes the old one first. When that delete fails the old
/// secret is still on the server, so it stays on record and the person is told.
#[test]
fn a_replaced_secret_that_could_not_be_deleted_is_kept_and_reported() {
    use crate::app::github_access::Choice;
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    let a = BoxRef::new("demo", &s.hosts[0].boxes.iter().find(|b| !b.is_archived()).unwrap().id);
    s.set_onboarding_agent(&a);
    let p = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap();
    s.apply_proposal(reply_for(&s, a.clone(), s.shell.onboarding.attempt, Some(p.clone())));
    s.shell.onboarding.github.choice = Choice::Paste;
    s.shell.onboarding.github.stale = vec![("sec_old".into(), "github-a-b".into())];
    let source = s.onboarding_source().unwrap();
    s.shell.onboarding.creating = true;
    s.apply_manager_created(crate::app::onboarding::CreatedReply {
        host: "demo".into(),
        generation: s.hosts[0].generation,
        source,
        proposal: p,
        staged: None,
        made: Some(("sec_new".into(), "github-a-b-2".into())),
        left_behind: vec![("sec_old".into(), "The server is busy.".into())],
        result: Err(crate::client::ClientError::new("the pool is busy")),
    });
    let g = &s.shell.onboarding.github;
    assert_eq!(
        g.stale.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["sec_old"],
        "still on record for a retry"
    );
    let why = g.discard_error.clone().expect("and it says so");
    assert!(why.contains("github-a-b") && why.contains("still on the server"), "{why}");
    // Retiring the new secret later (the proposal changes) must not drop the earlier one.
    let narrow = Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["a/b","a/c"],"job":"j","ready":true}"#).unwrap();
    s.apply_proposal(reply_for(&s, a.clone(), s.shell.onboarding.attempt, Some(narrow)));
    let ids: Vec<_> = s.shell.onboarding.github.stale.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["sec_old", "sec_new"], "both are kept for replacement");
}

/// A create that fails after saving its secret, answered after a narrower proposal was read,
/// must not put its older, wider secret back where the next click would bind it.
#[test]
fn a_failed_creates_late_secret_is_never_bound_to_a_changed_proposal() {
    use crate::app::github_access::{Choice, Plan};
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    let a = BoxRef::new("demo", &s.hosts[0].boxes.iter().find(|b| !b.is_archived()).unwrap().id);
    s.set_onboarding_agent(&a);
    let wide = Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["a/b","a/c"],"job":"j","ready":true}"#).unwrap();
    let narrow = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap();
    s.apply_proposal(reply_for(&s, a.clone(), s.shell.onboarding.attempt, Some(wide.clone())));
    s.shell.onboarding.github.choice = Choice::Paste;
    let source = s.onboarding_source().unwrap();
    s.shell.onboarding.creating = true;
    // The narrower proposal is read while the create for the wide one is in flight.
    s.apply_proposal(reply_for(&s, a.clone(), s.shell.onboarding.attempt, Some(narrow)));
    s.apply_manager_created(crate::app::onboarding::CreatedReply {
        host: "demo".into(),
        generation: s.hosts[0].generation,
        source,
        proposal: wide,
        staged: None,
        made: Some(("sec_wide".into(), "github-a-b".into())),
        left_behind: Vec::new(),
        result: Err(crate::client::ClientError::new("the pool is busy")),
    });
    let g = &s.shell.onboarding.github;
    assert!(g.made.is_none(), "the wide secret is not installed for reuse");
    assert_eq!(g.stale.first().map(|(id, _)| id.as_str()), Some("sec_wide"), "it is set aside for replacement");
    assert!(s.github_needs_token(), "a token is asked for again");
    s.shell.onboarding.github.token.replace_text("ghp_new");
    assert!(matches!(s.github_plan(), Some(Plan::Replace(old, _)) if old == ["sec_wide"]));
    // And a secret that did get in with another reach is not bound either.
    let g = &mut s.shell.onboarding.github;
    g.made = Some(("sec_x".into(), "github-a-b".into()));
    g.made_for = Some(crate::app::github_access::Reach::of(
        &Proposal::parse(r#"{"name":"m","repo":"z/z","job":"j","ready":true}"#).unwrap(),
    ));
    assert!(!matches!(s.github_plan(), Some(Plan::Secret(..))), "not bound");
}
