use super::*;

#[test]
fn a_connected_computer_makes_the_manager_then_names_and_tags_it() {
    use crate::client::Operation;
    let mut s = proposed_step();
    let server = on_a_connected_computer(&mut s, false);
    let before = manager_count(&s);
    s.create_proposed_manager();
    s.create_proposed_manager();
    for t in 0..6 {
        s.tick(300.0 + f64::from(t) * 6.0);
    }
    let asked = server.asked.lock().unwrap().clone();
    let creates: Vec<_> = asked.iter().filter(|r| r.operation == Operation::CreateBox).collect();
    assert_eq!(creates.len(), 1, "pressing it twice made one");
    assert_eq!(creates[0].repository.as_deref(), Some("you/terraform-manager"), "it starts in its own repo");
    let prompt = creates[0].prompt.as_deref().unwrap();
    assert!(prompt.contains("acme/terraform-docs"), "what it watches");
    assert!(prompt.contains("fork you/terraform-provider-acme"), "its fork");
    assert_eq!(creates[0].discobox_api, Some(true));
    assert!(creates[0].prompt.as_deref().unwrap().contains("Triage new issues every morning"), "the standing job");
    let metas: Vec<_> = asked.iter().filter(|r| r.action.as_deref() == Some("meta")).collect();
    assert_eq!(metas.len(), 1, "named and tagged once");
    assert_eq!(metas[0].name.as_deref(), Some("terraform-manager"));
    let tags = metas[0].tags.as_ref().unwrap();
    assert_eq!(tags.get("manager").map(String::as_str), Some(""));
    assert_eq!(tags.get("factory").map(String::as_str), Some("discobox-ai/factory-demo"));
    assert_eq!(tags.get("repo").map(String::as_str), Some("acme/terraform-provider-acme"));
    assert!(tags.contains_key(crate::features::managers::HUE_TAG), "its hue goes with the tags the server keeps");
    assert_eq!(manager_count(&s), before + 1);
    assert!(s.onboarding.created().is_some(), "Created once it is tagged");
}

fn asked_of(server: &Server, op: crate::client::Operation) -> Vec<crate::client::Request> {
    server.asked.lock().unwrap().iter().filter(|r| r.operation == op).cloned().collect()
}

fn ops(server: &Server) -> Vec<crate::client::Operation> {
    server.asked.lock().unwrap().iter().map(|r| r.operation).collect()
}

#[test]
fn a_pasted_github_token_is_saved_first_and_the_manager_is_created_with_it_bound_in_one_request() {
    use crate::client::Operation;
    use crate::features::github::Progress;
    let mut s = proposed_step();
    let server = on_a_connected_computer(&mut s, false);
    s.act_github(crate::features::github::GithubAction::Choose { choice: "paste".into() });
    // Choosing to paste and pasting nothing doesn't create anything.
    s.create_proposed_manager();
    assert!(!s.onboarding.creating() && asked_of(&server, Operation::CreateBox).is_empty());
    s.github.set_token("ghp_not_a_real_token");
    create_and_settle(&mut s);
    let made = asked_of(&server, Operation::CreateSecret);
    assert_eq!(made.len(), 1);
    let payload = made[0].payload.clone().unwrap();
    assert_eq!(payload["name"], "github-acme-terraform-provider-acme");
    assert_eq!(payload["type"], "token");
    assert_eq!(payload["maxBindingTTLSeconds"], 0);
    let routes = payload["routes"].as_array().unwrap();
    assert_eq!(routes[0]["hosts"][0], "github.com");
    // Through the fork: pushes to the fork and its own repo, reads of the upstreams.
    assert_eq!(routes[0]["paths"][0], "/you/terraform-provider-acme.git/**");
    assert_eq!(routes[1]["paths"][0], "/repos/you/terraform-provider-acme/**");
    assert_eq!(routes[2]["paths"][0], "/you/terraform-manager.git/**");
    let has = |path: &str, methods: serde_json::Value| {
        routes.iter().any(|r| r["paths"].as_array().unwrap().iter().any(|p| p == path) && r["methods"] == methods)
    };
    assert!(has("/repos/acme/terraform-provider-acme/**", serde_json::json!(["GET", "HEAD"])), "upstream is read");
    assert!(has("/repos/acme/terraform-docs/**", serde_json::json!(["GET", "HEAD"])));
    assert!(has("/repos/acme/terraform-provider-acme/pulls", serde_json::json!(["POST"])), "PRs go upstream");
    assert_eq!(routes.last().unwrap()["graphql"]["operations"][0], "query");
    assert!(made[0].sensitive_value.is_some(), "the token travels as the sensitive value");
    assert!(!payload.to_string().contains("ghp_"), "and never in the payload");
    // The secret first, then one create that carries its binding: nothing binds afterwards.
    let order = ops(&server);
    let at = |op| order.iter().position(|o| *o == op).unwrap();
    assert!(at(Operation::CreateSecret) < at(Operation::CreateBox));
    let creates = asked_of(&server, Operation::CreateBox);
    assert_eq!(creates.len(), 1);
    assert_eq!(
        creates[0].payload.as_ref().unwrap()["bindings"],
        serde_json::json!([{"secret":"demo-secret-1","envVar":"GH_TOKEN","use":true,"delegate":true}])
    );
    assert!(s.onboarding.created().is_some());
    assert!(matches!(s.github.progress(), Progress::Done(_)));
    assert!(s.github.token().text.is_empty(), "the field was cleared");
}

#[test]
fn an_existing_github_secret_is_picked_and_bound_in_the_create_without_making_another() {
    use crate::client::Operation;
    let mut s = proposed_step();
    let server = on_a_connected_computer(&mut s, false);
    s.github.set_secrets(vec![("demo-github".into(), "github-acme".into())], true);
    s.act_github(crate::features::github::GithubAction::Choose { choice: "not-a-secret".into() });
    assert_eq!(*s.github.choice(), crate::features::github::Choice::None, "only a listed one");
    s.act_github(crate::features::github::GithubAction::Choose { choice: "demo-github".into() });
    create_and_settle(&mut s);
    assert!(asked_of(&server, Operation::CreateSecret).is_empty(), "no new secret");
    let creates = asked_of(&server, Operation::CreateBox);
    assert_eq!(creates.len(), 1);
    assert_eq!(creates[0].payload.as_ref().unwrap()["bindings"][0]["secret"], "demo-github");
    assert_eq!(creates[0].payload.as_ref().unwrap()["bindings"][0]["delegate"], true);
    assert!(s.onboarding.created().is_some());
}

#[test]
fn with_no_github_choice_the_create_binds_nothing() {
    use crate::client::Operation;
    let mut s = proposed_step();
    let server = on_a_connected_computer(&mut s, false);
    create_and_settle(&mut s);
    assert!(s.onboarding.created().is_some());
    assert!(asked_of(&server, Operation::CreateSecret).is_empty());
    assert!(asked_of(&server, Operation::CreateBox)[0].payload.is_none(), "no bindings, no secrets");
}

#[test]
fn a_failed_create_keeps_the_new_secret_for_try_again_or_deletes_it_on_request() {
    use crate::client::Operation;
    let mut s = proposed_step();
    let agent_box = agent_of(&s);
    let server = on_a_connected_computer(&mut s, false);
    server.fail_once.lock().unwrap().push(Operation::CreateBox);
    s.act_github(crate::features::github::GithubAction::Choose { choice: "paste".into() });
    s.github.set_token("ghp_not_a_real_token");
    create_and_settle(&mut s);
    assert!(s.onboarding.created().is_none(), "no manager: the task and its binding are one request");
    assert!(s.onboarding.create_error().as_deref().unwrap().contains("Couldn’t create the manager"));
    let (id, name) = s.github.made().cloned().expect("the secret exists");
    assert_eq!(name, "github-acme-terraform-provider-acme");
    assert!(s.github.token().text.is_empty(), "the token is in the server's secret now");
    // Try again reuses the secret: no second one, and the box is made with its binding.
    restore_agent(&mut s, &agent_box);
    create_and_settle(&mut s);
    assert!(s.onboarding.created().is_some(), "{:?}", s.onboarding.create_error());
    assert_eq!(asked_of(&server, Operation::CreateSecret).len(), 1);
    let creates = asked_of(&server, Operation::CreateBox);
    assert_eq!(creates.len(), 2);
    assert_eq!(creates[1].payload.as_ref().unwrap()["bindings"][0]["secret"], id);

    // Or the person deletes it instead: it is deleted on the server, and a new token is wanted.
    let mut s = proposed_step();
    let agent_box2 = agent_of(&s);
    let server = on_a_connected_computer(&mut s, false);
    server.fail_once.lock().unwrap().push(Operation::CreateBox);
    s.act_github(crate::features::github::GithubAction::Choose { choice: "paste".into() });
    s.github.set_token("ghp_not_a_real_token");
    create_and_settle(&mut s);
    let id = s.github.made().cloned().unwrap().0;
    // A Delete drawn for another saved secret deletes nothing (cx4 additional P3).
    s.act_github(crate::features::github::GithubAction::Discard { id: "an-earlier-secret".into() });
    for t in 0..4 {
        s.tick(400.0 + f64::from(t));
    }
    assert!(asked_of(&server, Operation::DeleteSecret).is_empty(), "the press was for another secret");
    assert!(s.github.made().is_some());
    s.act_github(crate::features::github::GithubAction::Discard { id: id.clone() });
    for t in 0..4 {
        s.tick(500.0 + f64::from(t));
    }
    let deleted = asked_of(&server, Operation::DeleteSecret);
    assert_eq!(deleted.len(), 1);
    assert_eq!(deleted[0].secret_id.as_deref(), Some(id.as_str()));
    assert!(s.github.made().is_none());
    restore_agent(&mut s, &agent_box2);
    s.create_proposed_manager();
    assert!(!s.onboarding.creating(), "a new token is wanted");
    assert_eq!(asked_of(&server, Operation::CreateBox).len(), 1);
}

#[test]
fn when_the_token_cannot_be_saved_no_box_is_made_and_the_token_stays_to_try_again() {
    use crate::client::Operation;
    let mut s = proposed_step();
    let agent_box = agent_of(&s);
    let server = on_a_connected_computer(&mut s, false);
    server.fail_once.lock().unwrap().push(Operation::CreateSecret);
    s.act_github(crate::features::github::GithubAction::Choose { choice: "paste".into() });
    s.github.set_token("ghp_not_a_real_token");
    create_and_settle(&mut s);
    assert!(asked_of(&server, Operation::CreateBox).is_empty(), "nothing is created");
    let said = s.onboarding.create_error().clone().unwrap();
    assert!(said.contains("Couldn’t save the GitHub token"), "{said}");
    assert!(s.github.made().is_none());
    assert_eq!(s.github.token().text, "ghp_not_a_real_token", "still there to retry");
    let before = ops(&server).len();
    restore_agent(&mut s, &agent_box);
    create_and_settle(&mut s);
    assert!(ops(&server)[before..].contains(&Operation::CreateSecret), "tried the secret again");
    assert!(s.onboarding.created().is_some());
    assert_eq!(asked_of(&server, Operation::CreateSecret).len(), 2);
}

/// cx5:t3. After a failed create saved A, Try again is bound to A: once A is deleted (or while it
/// is being deleted) the same press is another confirmation, and nothing is created meanwhile.
#[test]
fn try_again_is_bound_to_the_saved_secret_and_waits_out_its_deletion() {
    use crate::client::Operation;
    use crate::features::github::GithubAction;
    let mut s = proposed_step();
    let agent = agent_of(&s);
    let server = on_a_connected_computer(&mut s, false);
    server.fail_once.lock().unwrap().push(Operation::CreateBox);
    s.act_github(GithubAction::Choose { choice: "paste".into() });
    s.github.set_token("ghp_first_secret_value");
    create_and_settle(&mut s);
    let saved = s.github.made().cloned().expect("A was saved");
    let with_a = s.confirmation().unwrap();
    s.act_github(GithubAction::Discard { id: saved.0.clone() });
    assert!(s.github.discarding());
    assert_ne!(with_a, s.confirmation().unwrap(), "deleting changes what Try again confirms");
    // A press carrying the old confirmation, or any during the deletion, creates nothing.
    s.now += 10.0;
    restore_agent(&mut s, &agent);
    s.act_onboarding(crate::features::onboarding::OnboardingAction::Create { shown: s.confirmation() });
    assert_eq!(asked_of(&server, Operation::CreateSecret).len(), 1, "no second secret during the deletion");
    for t in 0..4 {
        s.tick(900.0 + f64::from(t));
    }
    assert!(s.github.made().is_none());
    assert_ne!(with_a, s.confirmation().unwrap(), "and once it is gone it is another confirmation");
}
