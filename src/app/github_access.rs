//! GitHub access for the manager onboarding creates (SPEC §11, "Its access").
//!
//! The person picks a GitHub secret the server already holds, or pastes a token. A pasted token
//! becomes a `token` secret named `github-<owner>-<repo>`, held to the one repository, and either
//! kind is then given to the new manager as `GH_TOKEN` with the right to delegate it to the boxes
//! the manager leads. The token goes straight to the server and is cleared from the field.
//!
//! The seam for "Sign in with GitHub" (OAuth device flow) is `Choice`: a third variant would make
//! the secret by the flow instead of by paste, and everything after the secret exists is shared.

use super::{Msg, State};
use crate::client::{Operation, Request, Result};
use serde_json::{Value, json};
use zeroize::Zeroizing;

/// The variable the manager finds it in.
pub const ENV: &str = "GH_TOKEN";
/// `CreateSecretBody.maxBindingTTLSeconds`: "0 lets bindings never lapse". A binding that names no
/// `ttlSeconds` takes the secret's limit, so the manager keeps it until it is removed.
const NEVER_LAPSES: u64 = 0;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Choice {
    /// No GitHub access: the manager reads what the onboarding agent could read, nothing more.
    #[default]
    None,
    /// A GitHub secret the server already holds, by id.
    Existing(String),
    /// A token to paste, made into a secret.
    Paste,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Progress {
    #[default]
    Idle,
    /// The manager was made with the secret bound: the secret's name.
    Done(String),
}

#[derive(Default)]
pub struct GithubAccess {
    pub choice: Choice,
    /// The GitHub secrets the server holds: id and name.
    pub secrets: Vec<(String, String)>,
    pub secrets_read: bool,
    pub token: rune::TextEdit,
    pub progress: Progress,
    /// The secret made from the pasted token, id and name. It exists before the manager does, so
    /// when the create fails it is kept for *Try again*, or deleted on request.
    pub made: Option<(String, String)>,
    /// What `made` was routed for. A proposal that has changed since needs its own secret.
    pub made_for: Option<Reach>,
    /// `made` secrets the proposal has outgrown, or that could not be deleted: replaced (deleted, then made again) when the
    /// manager is next created.
    pub stale: Vec<(String, String)>,
    /// Deleting `made` is under way.
    pub discarding: bool,
    pub discard_error: Option<String>,
}

/// What *Create it* binds into the manager's create request.
pub enum Plan {
    /// No GitHub access.
    Nothing,
    /// A secret that exists: by id, and its name.
    Secret(String, String),
    /// A token to make into a secret first.
    Token(Zeroizing<String>),
    /// The same, after deleting the secrets earlier proposals made (by id).
    Replace(Vec<String>, Zeroizing<String>),
}

/// What the manager needs of GitHub, by repository: read the upstreams it only watches, push to
/// the fork and its own configuration repository, and open pull requests upstream.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    /// Read only: git fetch, the pages and the REST API's GETs.
    pub read: Vec<String>,
    /// Read and write: git push, and every REST call.
    pub write: Vec<String>,
    /// Pull requests (and comments on them) opened here, without any other write.
    pub pull_requests: Vec<String>,
}

impl Reach {
    /// From a proposal. Through a fork the watched repositories are upstreams: read, and a pull
    /// request opened on them; the fork and the configuration repository are pushed to. With no
    /// fork the manager works on the watched repositories themselves.
    pub fn of(p: &super::onboarding::Proposal) -> Self {
        let mut write: Vec<String> = Vec::new();
        let mut read: Vec<String> = Vec::new();
        let mut pull_requests = Vec::new();
        if p.fork.is_empty() {
            write.extend(p.watch.iter().cloned());
        } else {
            read.extend(p.watch.iter().cloned());
            pull_requests.extend(p.watch.iter().cloned());
            write.push(p.fork.clone());
        }
        if !p.config_repo.is_empty() {
            write.push(p.config_repo.clone());
        }
        let mut seen = std::collections::HashSet::new();
        write.retain(|r| seen.insert(r.to_lowercase()));
        read.retain(|r| !write.iter().any(|w| w.eq_ignore_ascii_case(r)));
        pull_requests.retain(|r| !write.iter().any(|w| w.eq_ignore_ascii_case(r)));
        Self { read, write, pull_requests }
    }

    pub fn is_empty(&self) -> bool {
        self.read.is_empty() && self.write.is_empty() && self.pull_requests.is_empty()
    }
}

/// The routes a secret may be sent on, as the server's structured routes.
pub fn routes(reach: &Reach) -> Vec<Value> {
    let clean = |r: &String| r.trim().trim_matches('/').to_owned();
    let mut out = Vec::new();
    for repo in reach.write.iter().map(clean) {
        out.push(json!({"hosts":["github.com"],"paths":[format!("/{repo}.git/**"), format!("/{repo}/**")]}));
        out.push(json!({"hosts":["api.github.com"],"paths":[format!("/repos/{repo}/**")]}));
    }
    for repo in reach.read.iter().map(clean) {
        out.push(json!({"hosts":["github.com"],"methods":["GET","HEAD"],"paths":[format!("/{repo}.git/**"), format!("/{repo}/**")]}));
        // `git fetch` asks with a POST.
        out.push(json!({"hosts":["github.com"],"methods":["POST"],"paths":[format!("/{repo}.git/git-upload-pack")]}));
        out.push(json!({"hosts":["api.github.com"],"methods":["GET","HEAD"],"paths":[format!("/repos/{repo}/**")]}));
    }
    for repo in reach.pull_requests.iter().map(clean) {
        out.push(json!({"hosts":["api.github.com"],"methods":["POST"],
            "paths":[format!("/repos/{repo}/pulls"), format!("/repos/{repo}/issues/*/comments")]}));
        out.push(json!({"hosts":["api.github.com"],"methods":["PATCH"],"paths":[format!("/repos/{repo}/pulls/*")]}));
    }
    out.push(json!({"hosts":["api.github.com"],"paths":["/graphql"],"graphql":{"operations":["query"]}}));
    out
}

/// `CreateSecretBody` without its `value` (which travels as the sensitive token): a `token` secret
/// held to the reach's routes, whose bindings never lapse.
pub fn secret_payload(reach: &Reach, name: &str) -> Value {
    json!({"name": name, "type": "token", "routes": routes(reach), "maxBindingTTLSeconds": NEVER_LAPSES})
}

/// `SandboxBindingInput`, one of `CreateSandboxBody.bindings`: made in the transaction that creates
/// the box, so a create that can't bind creates nothing. `use` delivers the sentinel in `envVar`;
/// `delegate` lets the manager hand it to the boxes it leads. No `routes` (the secret's own apply)
/// and no `ttlSeconds` (the secret's limit applies).
pub fn binding_input(secret: &str) -> Value {
    json!({"secret": secret, "envVar": ENV, "use": true, "delegate": true})
}

/// `github-<owner>-<repo>`, safe as a secret name.
pub fn secret_name(repo: &str) -> String {
    let tail: String =
        repo.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' { c } else { '-' }).collect();
    format!("github-{}", tail.trim_matches('-'))
}

/// What the reach amounts to, in plain words.
pub fn reach_words(reach: &Reach) -> String {
    let list = |v: &[String]| v.join(", ");
    let mut parts = Vec::new();
    if !reach.write.is_empty() {
        parts.push(format!("read and push to {}", list(&reach.write)));
    }
    if !reach.read.is_empty() {
        parts.push(format!("read {}", list(&reach.read)));
    }
    if !reach.pull_requests.is_empty() {
        parts.push(format!("open pull requests on {}", list(&reach.pull_requests)));
    }
    parts.join("; ")
}

/// What the choice grants, in plain words.
pub fn grants(repo: &str, reach: &Reach, choice: &Choice, name: Option<&str>) -> String {
    match choice {
        Choice::None => "No GitHub access. It can use the Discobox API on the boxes it leads, and nothing else.".into(),
        Choice::Existing(_) => format!(
            "Gives it {} as {ENV}, only where that secret’s own routes allow. It can pass it on to the boxes it leads. The token never enters the box.",
            name.unwrap_or("that secret")
        ),
        Choice::Paste => format!(
            "Saves your token as {} and gives it {ENV}, to {}, and GraphQL queries. It can pass it on to the boxes it leads, and keeps it until you remove it. The token never enters the box.",
            secret_name(repo),
            if reach.is_empty() { "reach nothing yet".to_owned() } else { reach_words(reach) }
        ),
    }
}

/// Is this server secret a GitHub one: sent to GitHub's own hosts, or (with no routes to say
/// otherwise) named `github-…`. A name that only contains "github", or a host that only ends in
/// it, is not enough: such a secret could be sent anywhere.
pub(crate) fn is_github(secret: &Value) -> bool {
    let has_routes = secret["routes"].as_array().is_some_and(|r| !r.is_empty());
    let named = secret["name"].as_str().is_some_and(|n| n.to_ascii_lowercase().starts_with("github-"));
    secret["id"].as_str().is_some() && (crate::github_accounts::reaches_github(secret) || (named && !has_routes))
}

impl State {
    /// Read the GitHub secrets the server holds, once per visit to the step.
    pub fn read_github_secrets(&mut self) {
        if self.shell.onboarding.github.secrets_read {
            return;
        }
        let Some(agent) = self.shell.onboarding.agent.clone() else { return };
        let Some(h) = self.host(&agent.host).filter(|h| h.connection.is_connected()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, host, generation) = (h.client.clone(), h.id.clone(), h.generation);
        let attempt = self.shell.onboarding.attempt;
        self.shell.onboarding.github.secrets_read = true;
        self.jobs.spawn(move || {
            let secrets = client
                .perform(&Request::new(Operation::Secrets).project(project))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .map(|v| {
                    v["secrets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|s| is_github(s))
                        .map(|s| {
                            (s["id"].as_str().unwrap_or("").to_owned(), s["name"].as_str().unwrap_or("").to_owned())
                        })
                        .collect()
                })
                .unwrap_or_default();
            Msg::GithubSecrets { host, generation, attempt, secrets }
        });
    }

    /// Whether an answer for `host` in `attempt` is still for the conversation on screen: the same
    /// computer's connection, the same onboarding box's computer, and the same attempt.
    fn is_onboarding_target(&self, host: &str, generation: u64, attempt: u64) -> bool {
        let o = &self.shell.onboarding;
        self.host(host).is_some_and(|h| h.generation == generation)
            && o.attempt == attempt
            && o.owner_host() == Some(host)
    }

    pub(super) fn apply_github_secrets(
        &mut self,
        host: &str,
        generation: u64,
        attempt: u64,
        secrets: Vec<(String, String)>,
    ) {
        if self.is_onboarding_target(host, generation, attempt) {
            self.shell.onboarding.github.secrets = secrets;
        }
    }

    /// Pick how the manager gets GitHub: `none`, `paste`, or a secret's id.
    pub fn choose_github(&mut self, choice: &str) {
        let g = &mut self.shell.onboarding.github;
        if matches!(g.progress, Progress::Done(_)) {
            return;
        }
        g.choice = match choice {
            "none" | "" => Choice::None,
            "paste" => Choice::Paste,
            id if g.secrets.iter().any(|(s, _)| s == id) => Choice::Existing(id.to_owned()),
            _ => return,
        };
        g.progress = Progress::Idle;
    }

    /// Whether *Create it* must wait for a token the person chose to paste.
    pub fn github_needs_token(&self) -> bool {
        let g = &self.shell.onboarding.github;
        g.choice == Choice::Paste && g.made.is_none() && g.token.text.trim().is_empty()
    }

    /// The proposal changed since a secret was made for it: that secret's routes no longer match
    /// what the card says, so it is set aside rather than reused.
    pub(super) fn retire_stale_github_secret(&mut self) {
        let Some(proposal) = self.shell.onboarding.proposal.clone() else { return };
        let g = &mut self.shell.onboarding.github;
        if g.made.is_some() && g.made_for.as_ref() != Some(&Reach::of(&proposal)) {
            g.stale.extend(g.made.take());
            g.made_for = None;
        }
    }

    /// Whether the secret made from a pasted token was routed for the reach of the proposal now on
    /// screen. A secret made for any other reach is never bound.
    fn made_secret_fits(&self) -> bool {
        let o = &self.shell.onboarding;
        match (&o.github.made_for, o.proposal.as_ref().map(Reach::of)) {
            (Some(made), Some(wanted)) => *made == wanted,
            (None, _) => false,
            (Some(_), None) => true,
        }
    }

    /// What *Create it* will bind, read from the choice. `None`: a token is wanted and not there.
    pub fn github_plan(&self) -> Option<Plan> {
        let g = &self.shell.onboarding.github;
        match &g.choice {
            Choice::None => Some(Plan::Nothing),
            Choice::Existing(id) => {
                g.secrets.iter().find(|(s, _)| s == id).map(|(id, name)| Plan::Secret(id.clone(), name.clone()))
            }
            Choice::Paste => match g.made.as_ref().filter(|_| self.made_secret_fits()) {
                Some((id, name)) => Some(Plan::Secret(id.clone(), name.clone())),
                None => {
                    Some(g.token.text.trim().to_owned()).filter(|t| !t.is_empty()).map(|t| match g.stale.is_empty() {
                        false => Plan::Replace(g.stale.iter().map(|(id, _)| id.clone()).collect(), Zeroizing::new(t)),
                        true => Plan::Token(Zeroizing::new(t)),
                    })
                }
            },
        }
    }

    /// The manager was made with its GitHub binding: say which secret.
    pub(super) fn github_bound(&mut self) {
        let g = &mut self.shell.onboarding.github;
        let name = match &g.choice {
            Choice::None => return,
            Choice::Existing(id) => g.secrets.iter().find(|(s, _)| s == id).map(|(_, n)| n.clone()),
            Choice::Paste => g.made.as_ref().map(|(_, n)| n.clone()),
        };
        g.progress = Progress::Done(name.unwrap_or_default());
    }

    /// Delete the secret made from the pasted token, after a create that failed. The token is gone
    /// with it, so *Create it* asks for one again.
    pub fn discard_github_secret(&mut self) {
        let g = &self.shell.onboarding.github;
        let (Some((secret, _)), false) = (g.made.clone(), g.discarding) else { return };
        let Some(agent) = self.shell.onboarding.agent.clone() else { return };
        let Some(h) = self.host(&agent.host).filter(|h| h.connection.is_connected()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, host, generation) = (h.client.clone(), h.id.clone(), h.generation);
        let attempt = self.shell.onboarding.attempt;
        let g = &mut self.shell.onboarding.github;
        g.discarding = true;
        g.discard_error = None;
        self.jobs.spawn(move || {
            let mut request = Request::new(Operation::DeleteSecret).project(project);
            request.secret_id = Some(secret);
            let result = client.perform(&request).map(drop);
            Msg::GithubDiscarded { host, generation, attempt, result }
        });
    }

    pub(super) fn apply_github_discarded(&mut self, host: &str, generation: u64, attempt: u64, result: Result<()>) {
        if !self.is_onboarding_target(host, generation, attempt) {
            return;
        }
        let g = &mut self.shell.onboarding.github;
        g.discarding = false;
        match result {
            Ok(()) => g.made = None,
            Err(e) => g.discard_error = Some(format!("Couldn’t delete the saved secret. {}", e.message)),
        }
    }
}

/// What `create_with_access` made: the secret from a pasted token (id, name), which secrets it
/// replaced could not be deleted (id, why), and the create's answer.
pub type CreateOutcome = (Option<(String, String)>, Vec<(String, String)>, Result<Vec<u8>>);

/// Makes the manager's box, with the GitHub secret bound in the same transaction
/// (`CreateSandboxBody.bindings`), after making the secret from a pasted token. Returns the secret
/// that was made, so a failed create can keep or delete it, and the create's answer.
pub fn create_with_access(
    client: &dyn crate::client::Client,
    project: &str,
    repo: &str,
    reach: &Reach,
    mut request: Request,
    plan: Plan,
) -> CreateOutcome {
    let mut made = None;
    // Set when the earlier secret could not be deleted, so the caller keeps it to retry.
    let mut left_behind = Vec::new();
    let secret = match plan {
        Plan::Nothing => None,
        Plan::Secret(id, _) => Some(id),
        plan @ (Plan::Token(_) | Plan::Replace(..)) => {
            let token = match plan {
                Plan::Replace(old, token) => {
                    // What the earlier proposals made goes first; one that is already gone is no
                    // reason to stop.
                    for old in old {
                        let mut delete = Request::new(Operation::DeleteSecret).project(project);
                        delete.secret_id = Some(old.clone());
                        if let Err(e) = client.perform(&delete)
                            && e.http_status != Some(404)
                        {
                            left_behind.push((old, e.message));
                        }
                    }
                    token
                }
                Plan::Token(token) => token,
                _ => unreachable!("matched above"),
            };
            let name = secret_name(repo);
            let mut create = Request::new(Operation::CreateSecret).project(project);
            create.payload = Some(secret_payload(reach, &name));
            create.sensitive_value = Some(token);
            let id = match client.perform(&create) {
                Ok(body) => {
                    serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["id"].as_str().map(str::to_owned))
                }
                Err(e) => {
                    return (
                        None,
                        left_behind,
                        Err(crate::client::ClientError::new(format!("Couldn’t save the GitHub token. {}", e.message))),
                    );
                }
            };
            let Some(id) = id.filter(|id| !id.is_empty()) else {
                return (
                    None,
                    left_behind,
                    Err(crate::client::ClientError::new(
                        "Couldn’t save the GitHub token. The server did not confirm it.",
                    )),
                );
            };
            made = Some((id.clone(), name));
            Some(id)
        }
    };
    request.payload = secret.map(|secret| json!({ "bindings": [binding_input(&secret)] }));
    (made, left_behind, client.perform(&request))
}

/// Pins to the server's OpenAPI (`api/openapi/server.yaml`, copied from main). Each fixture is a
/// document the spec's schema allows, and each allowed-key list is the schema's `properties`, so a
/// field the spec doesn't have (the server refuses unknown ones: `additionalProperties: false`)
/// fails here.
#[cfg(test)]
mod spec_pins {
    use super::*;
    use crate::app::shell::{Login, login_of};
    use serde_json::json;

    const CREATE_SECRET_BODY: &[&str] = &[
        "$schema",
        "allowRaw",
        "format",
        "maxBindingTTLSeconds",
        "refreshCommand",
        "ttlSeconds",
        "routes",
        "valueExpiresAt",
        "name",
        "type",
        "value",
    ];
    const SECRET_ROUTE_INPUT: &[&str] =
        &["blocked", "body", "graphql", "hosts", "mcp", "methods", "paths", "websocket"];
    const SECRET_ROUTE_GRAPHQL: &[&str] = &["fields", "operations"];
    const SANDBOX_BINDING_INPUT: &[&str] = &["delegate", "envVar", "raw", "routes", "secret", "ttlSeconds", "use"];
    const CREATE_SANDBOX_BODY: &[&str] =
        &["$schema", "discoboxApi", "harnessName", "config", "origin", "poolId", "bindings"];
    #[allow(dead_code)]
    const CREATE_SECRET_BINDING_BODY: &[&str] = &[
        "$schema",
        "delegate",
        "envVar",
        "raw",
        "routes",
        "replaces",
        "secret",
        "target",
        "targetKind",
        "ttlSeconds",
        "use",
    ];

    fn only(object: &Value, allowed: &[&str], what: &str) {
        for key in object.as_object().unwrap().keys() {
            assert!(allowed.contains(&key.as_str()), "{what} has `{key}`, which the spec doesn't");
        }
    }

    /// CreateSecretBody (required: name, type, value; type enum token|oauth; value is SecretValue,
    /// whose `token` is "the credential itself (type=token)"; routes are SecretRouteInput, whose
    /// `hosts` has minItems 1; maxBindingTTLSeconds 0 "lets bindings never lapse").
    #[test]
    fn create_secret_for_a_token_matches_create_secret_body() {
        let reach = Reach { write: vec!["acme/web".into()], ..Reach::default() };
        let mut body = secret_payload(&reach, &secret_name("acme/web"));
        body["value"] = json!({"token": "x"});
        only(&body, CREATE_SECRET_BODY, "CreateSecretBody");
        for required in ["name", "type", "value"] {
            assert!(body.get(required).is_some(), "{required} is required");
        }
        assert_eq!(body["type"], "token");
        assert_eq!(body["maxBindingTTLSeconds"], 0);
        assert!(body["name"].as_str().unwrap().len() <= 200);
        only(&body["value"], &["token"], "SecretValue");
        let routes = body["routes"].as_array().unwrap();
        assert_eq!(routes.len(), 3);
        for route in routes {
            only(route, SECRET_ROUTE_INPUT, "SecretRouteInput");
            assert!(!route["hosts"].as_array().unwrap().is_empty(), "hosts has minItems 1");
            if let Some(graphql) = route.get("graphql") {
                only(graphql, SECRET_ROUTE_GRAPHQL, "SecretRouteGraphQL");
                for op in graphql["operations"].as_array().unwrap() {
                    assert!(["query", "mutation", "subscription"].contains(&op.as_str().unwrap()));
                }
            }
        }
        // Paths are whole-path patterns, `**` last: the repo's git and web paths, its REST API, GraphQL.
        assert_eq!(routes[0]["paths"], json!(["/acme/web.git/**", "/acme/web/**"]));
        assert_eq!(routes[1]["paths"], json!(["/repos/acme/web/**"]));
    }

    /// Read on what a manager watches, a push on its fork and its own config repo, a pull request
    /// opened upstream: no more than the work needs.
    #[test]
    fn a_fork_gets_pushes_and_the_upstream_only_reads_and_opens_pull_requests() {
        let reach = Reach {
            read: vec!["acme/web".into(), "acme/api".into()],
            write: vec!["me/web".into(), "me/cfg".into()],
            pull_requests: vec!["acme/web".into()],
        };
        let routes = routes(&reach);
        let find = |host: &str, path: &str| -> Vec<&Value> {
            routes
                .iter()
                .filter(|r| r["hosts"][0] == host && r["paths"].as_array().is_some_and(|p| p.iter().any(|x| x == path)))
                .collect()
        };
        // Reading the upstream: no method but GET/HEAD on its pages and API, and `git fetch`.
        let up = find("api.github.com", "/repos/acme/api/**");
        assert_eq!(up.len(), 1);
        assert_eq!(up[0]["methods"], json!(["GET", "HEAD"]));
        assert_eq!(find("github.com", "/acme/api.git/git-upload-pack")[0]["methods"], json!(["POST"]));
        assert!(find("github.com", "/acme/api.git/git-receive-pack").is_empty(), "no push upstream");
        // Writing the fork and the config repo: any method.
        for repo in ["me/web", "me/cfg"] {
            let w = find("api.github.com", &format!("/repos/{repo}/**"));
            assert_eq!(w.len(), 1, "{repo}");
            assert!(w[0].get("methods").is_none(), "{repo} may be written");
            assert_eq!(find("github.com", &format!("/{repo}.git/**")).len(), 1);
        }
        // A pull request is opened upstream, and only that.
        assert_eq!(find("api.github.com", "/repos/acme/web/pulls")[0]["methods"], json!(["POST"]));
        assert!(find("api.github.com", "/repos/acme/api/pulls").is_empty());
        // One GraphQL route, queries only.
        let graphql: Vec<_> = routes.iter().filter(|r| r.get("graphql").is_some()).collect();
        assert_eq!(graphql.len(), 1);
    }

    #[test]
    fn what_the_proposal_asks_of_github_follows_its_fork() {
        use crate::app::onboarding::Proposal;
        let forked = Proposal::parse(
            r#"{"name":"m","repo":"acme/web","watch":["acme/web","acme/api"],"fork":"me/web","self":"me/cfg"}"#,
        )
        .unwrap();
        let r = Reach::of(&forked);
        assert_eq!(r.read, ["acme/web", "acme/api"]);
        assert_eq!(r.write, ["me/web", "me/cfg"]);
        assert_eq!(r.pull_requests, ["acme/web", "acme/api"]);
        // No fork: the manager works on the repos themselves.
        let direct = Proposal::parse(r#"{"name":"m","repo":"acme/web","self":"me/cfg"}"#).unwrap();
        let r = Reach::of(&direct);
        assert!(r.read.is_empty(), "{:?}", r.read);
        assert_eq!(r.write, ["acme/web", "me/cfg"]);
        assert!(r.pull_requests.is_empty());
    }

    /// CreateSandboxBody.bindings, each a SandboxBindingInput (required: secret; envVar pattern
    /// ^[A-Za-z_][A-Za-z0-9_]*$ and required with use; `delegate` lets the new discobox hand it on;
    /// omitted ttlSeconds takes the secret's limit). Made in the transaction that creates the box.
    #[test]
    fn the_manager_create_binds_its_secret_as_a_sandbox_binding_input() {
        let binding = binding_input("github-acme-web");
        only(&binding, SANDBOX_BINDING_INPUT, "SandboxBindingInput");
        assert!(binding.get("secret").is_some());
        let env = binding["envVar"].as_str().unwrap();
        assert!(env.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_'));
        assert!(env.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        assert_eq!((binding["use"].as_bool(), binding["delegate"].as_bool()), (Some(true), Some(true)));
        assert!(binding.get("ttlSeconds").is_none() && binding.get("raw").is_none());
        // On the wire it is `bindings` beside `config`, which is what the request builds.
        let mut request = Request::new(Operation::CreateBox).project("p");
        request.harness_id = Some("h".into());
        request.payload = Some(json!({"bindings": [binding]}));
        let call = crate::client::api::create_box_body_for_test(&request);
        only(&call, CREATE_SANDBOX_BODY, "CreateSandboxBody");
        assert_eq!(call["bindings"][0]["secret"], "github-acme-web");
        assert!(call["config"].is_object(), "config is required");
    }

    /// ListSecretsBody / Secret / SecretOAuth (accessTokenExpiresAt is int64 unix milliseconds),
    /// ListBoundSecretsBody / BoundSecret and ListSecretRejectionsBody / SecretRejection, each with
    /// its required fields, read the way the harness details are assembled.
    #[test]
    fn spec_shaped_secrets_bindings_and_rejections_decide_the_sign_in() {
        let secrets = json!({"secrets": [{
            "id": "sec_1", "projectId": "default", "name": "claude-login", "type": "oauth",
            "maxBindingTTLSeconds": 0, "createdAt": "2026-12-01T10:00:00Z", "updatedAt": "2026-12-10T10:00:00Z",
            "routes": [{"hosts": ["api.anthropic.com"]}],
            "oauth": {"accessTokenExpiresAt": 1_800_003_600_000_i64, "refreshable": true,
                      "clientId": "c", "tokenUrl": "https://example.com/token", "scopes": ["user:inference"]}
        }]});
        let bound = json!({"boundSecrets": [{
            "secretId": "sec_1", "bindingId": "bnd_1", "from": "harnessConfig", "fromId": "harness_1",
            "use": true, "delegate": false, "routes": [[{"hosts": ["api.anthropic.com"]}]],
            "envName": "ignored", "envVar": "CLAUDE_CODE_OAUTH_TOKEN"
        }]});
        let rejections = json!({"secretRejections": [{
            "projectId": "default", "secretId": "sec_1", "host": "api.anthropic.com", "reason": "refresh-failed",
            "count": 3, "firstSeenAt": "2026-12-10T09:00:00Z", "lastSeenAt": "2026-12-10T10:00:00Z",
            "secretName": "claude-login", "secretType": "oauth", "harnessConfigId": "harness_1"
        }]});
        let details = |rej: &Value| {
            json!({
                "bindings": bound["boundSecrets"], "secrets": secrets["secrets"],
                "rejections": crate::client::api::harness::rejection_records(rej),
            })
        };
        let now = 1_800_000_000.0;
        assert_eq!(login_of(&details(&json!({"secretRejections": []})), now), Login::Saved);
        assert_eq!(login_of(&details(&rejections), now), Login::Refused);
        // The same secret, an hour later than its access token: refreshable, so unknown, not expired.
        assert_eq!(login_of(&details(&json!({"secretRejections": []})), now + 7200.0), Login::Unknown);
    }
    /// Only a secret sent to GitHub's own hosts can be bound as the manager's GitHub token.
    #[test]
    fn a_lookalike_secret_is_not_offered_as_github_access() {
        let secret = |name: &str, host: Option<&str>| {
            let routes = host.map(|h| json!([{"hosts": [h]}])).unwrap_or_else(|| json!([]));
            json!({"id": "s1", "name": name, "routes": routes})
        };
        assert!(is_github(&secret("anything", Some("api.github.com"))));
        assert!(is_github(&secret("github-acme-web", None)));
        assert!(!is_github(&secret("my-github-token", Some("evilgithub.com"))));
        assert!(!is_github(&secret("github-acme-web", Some("evil.example"))));
        assert!(!is_github(&secret("my-github-token", None)));
        assert!(!is_github(&secret("t", Some("github.com.evil.net"))));
    }
}
