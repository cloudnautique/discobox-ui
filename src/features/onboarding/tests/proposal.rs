use super::*;

#[test]
fn the_agents_brief_names_every_call_and_the_things_that_break_on_a_copy() {
    for needed in [
        "discobox run -d --discobox-api --no-project-skills -H claude-code",
        "discobox cp -p",
        "discobox release",
        "discobox rm",
        "roles/github-create-repo.json",
        "manager-<name>",
        "Pushing to discobox-ai/manager",
        "roles/github-push.json",
        "at most 32 policies",
        "~/.discobox/proposals/manager.diff",
        "never create a",
    ] {
        assert!(
            crate::features::onboarding::AGENT_PROMPT.to_lowercase().contains(&needed.to_lowercase())
                || needed.starts_with("at most"),
            "the brief should say {needed:?}"
        );
    }
    assert!(crate::features::onboarding::AGENT_PROMPT.contains("32 policies"));
    assert!(!crate::features::onboarding::AGENT_PROMPT.contains("--bind"), "Getting started has no GitHub to hand on");
}

#[test]
fn only_a_refusal_about_the_discobox_api_makes_the_app_fall_back_to_the_sheet() {
    assert!(crate::features::onboarding::refuses_api("discoboxApi: not allowed for this caller"));
    assert!(crate::features::onboarding::refuses_api("Discobox API access is off"));
    assert!(!crate::features::onboarding::refuses_api("the pool is full"));
}

/// A proposal file that doesn't parse can start with anything, a credential included: the log
/// says it didn't parse and how big it was, not how it starts.
#[test]
fn an_unreadable_proposal_is_logged_by_size_not_by_its_words() {
    use crate::client::files::FileOp;
    let client: crate::client::SharedClient = Arc::new(crate::client::DemoClient::new(false));
    let access = || crate::features::files::transfer::Access {
        client: client.clone(),
        project: "demo".into(),
        sandbox: "demo-manager".into(),
        progress: Arc::new(|_| {}),
    };
    let rt = crate::net::transport::runtime();
    let local = tempfile::tempdir().unwrap();
    std::fs::write(local.path().join("draft.json"), "hunter2-correct-horse is not json").unwrap();
    let trail = rt.block_on(async {
        for dir in ["~/.discobox", crate::features::onboarding::PROPOSALS] {
            let _ = access().request(dir, FileOp::Mkdir).await;
        }
        access()
            .upload(vec![local.path().join("draft.json")], crate::features::onboarding::PROPOSALS, true)
            .await
            .unwrap();
        crate::features::onboarding::read_proposal(access()).await.unwrap()
    });
    assert!(trail.0.is_none() && trail.1.contains("draft.json did not parse (33 bytes)"), "{}", trail.1);
    assert!(!trail.1.contains("hunter2"), "{}", trail.1);
}

#[test]
fn a_whole_proposal_is_ready_to_create() {
    let p = Proposal::parse(
        r#"{"name":"obot-manager","repo":"obot-platform/obot","job":"Triage issues","factory":"discobox-ai/factory"}"#,
    )
    .unwrap();
    assert!(p.can_create());
    assert_eq!((p.name.as_str(), p.factory.as_str()), ("obot-manager", "discobox-ai/factory"));
}

#[test]
fn what_a_real_agent_writes_is_read_leniently() {
    // Fenced, with a preamble, a BOM, other keys, and the names an agent reaches for.
    let fenced = "\u{feff}Here is the proposal:\n```json\n{\"manager\":\"m\",\"repository\":\"a/b\",\"task\":\"watch CI\",\"notes\":[1,2]}\n```\n";
    let p = Proposal::parse(fenced).unwrap();
    assert_eq!((p.name.as_str(), p.repo.as_str(), p.job.as_str()), ("m", "a/b", "watch CI"));
    assert!(p.ready, "all three known counts as ready");
    // Nested under `proposal`.
    let nested = Proposal::parse(r#"{"proposal":{"name":"m","repo":"a/b","job":"j"}}"#).unwrap();
    assert_eq!(nested.repo, "a/b");
    // A number where a string went.
    assert_eq!(Proposal::parse(r#"{"name":42,"repo":"a/b","job":"j"}"#).unwrap().name, "42");
}

#[test]
fn a_draft_is_shown_but_not_creatable_until_it_says_ready() {
    let draft = Proposal::parse(r#"{"repo":"a/b"}"#).unwrap();
    assert!(!draft.can_create(), "no name yet");
    let partly = Proposal::parse(r#"{"name":"m","repo":"a/b","ready":false}"#).unwrap();
    assert!(!partly.can_create(), "it said it isn't final");
    let agreed = Proposal::parse(r#"{"name":"m","repo":"a/b","ready":true}"#).unwrap();
    assert!(agreed.can_create(), "agreed without a job is still creatable");
}

#[test]
fn nothing_known_or_half_written_is_no_proposal() {
    assert!(Proposal::parse("").is_none());
    assert!(Proposal::parse("{}").is_none());
    assert!(Proposal::parse(r#"{"name":"m","repo":"#).is_none());
    assert!(Proposal::parse("not json at all").is_none());
}

/// The factory-demo model: a manager watches repos, may work through a fork, and has a
/// configuration repo of its own (`self`) seeded from a source.
#[test]
fn a_proposal_carries_what_it_watches_its_fork_and_its_own_config_repo() {
    let p = Proposal::parse(
        r#"{"name":"m","repo":"acme/web","watch":["acme/web","acme/api"],"fork":"me/web",
            "self":"me/factory-demo","source":"discobox-ai/factory-demo","job":"j","ready":true}"#,
    )
    .unwrap();
    assert_eq!(p.watch, ["acme/web", "acme/api"]);
    assert_eq!(p.fork, "me/web");
    assert_eq!(p.config_repo, "me/factory-demo");
    assert_eq!(p.factory, "discobox-ai/factory-demo", "the source it was seeded from");
    assert!(p.can_create());
    // Links, `.git`, a comma list and "none" are read the way a person would mean them; the
    // primary repository is always watched.
    let loose = Proposal::parse(
        r#"{"name":"m","repository":"https://github.com/acme/web.git","watch":"acme/api, acme/docs",
            "fork":"none","config":"https://github.com/me/cfg"}"#,
    )
    .unwrap();
    assert_eq!(loose.repo, "acme/web");
    assert_eq!(loose.watch, ["acme/web", "acme/api", "acme/docs"]);
    assert_eq!(loose.fork, "");
    assert_eq!(loose.config_repo, "me/cfg");
    // Something that isn't owner/name never reaches a route.
    let junk =
        Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["x y","../etc","c/d"],"fork":"nonsense"}"#).unwrap();
    assert_eq!(junk.watch, ["a/b", "c/d"]);
    assert_eq!(junk.fork, "");
}

/// The agent is told to work these out with the person, one question at a time.
#[test]
fn the_prompt_has_the_agent_work_out_watched_repos_the_fork_and_the_config_repo() {
    for needle in ["watch", "fork", "\"self\"", "factory-demo", "one question at a time"] {
        assert!(crate::features::onboarding::PROMPT.contains(needle), "the prompt never says {needle}");
    }
}

/// The prompt has the agent write `factory-demo` (no owner) for the public seed; that is the
/// seed, so a new or private configuration repository can still fall back to it.
#[test]
fn the_bare_factory_demo_literal_is_the_public_seed() {
    let proposal = |factory: &str, config: &str| Proposal {
        factory: factory.into(),
        config_repo: config.into(),
        ..Proposal::default()
    };
    let seed = Some("discobox-ai/factory-demo".to_owned());
    assert_eq!(crate::features::onboarding::seed_slug("factory-demo"), seed);
    assert_eq!(crate::features::onboarding::seed_slug(" `Factory-Demo`. "), seed);
    assert_eq!(
        crate::features::onboarding::source_choice(&proposal("factory-demo", "me/new-config")),
        (Some("me/new-config".to_owned()), seed.clone())
    );
    assert_eq!(crate::features::onboarding::source_choice(&proposal("factory-demo", "")), (seed.clone(), seed));
    assert_eq!(
        crate::features::onboarding::source_choice(&proposal("acme/fork", "")),
        (Some("acme/fork".to_owned()), Some("acme/fork".to_owned()))
    );
    assert_eq!(crate::features::onboarding::source_choice(&proposal("", "")), (None, None));
}
