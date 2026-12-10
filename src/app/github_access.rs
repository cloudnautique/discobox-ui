//! GitHub access for the manager onboarding creates (SPEC §11, "Its access").
//!
//! The person picks a GitHub secret the server already holds, or pastes a token. A pasted token
//! becomes a `token` secret named `github-<owner>-<repo>`, held to the one repository, and either
//! kind is then given to the new manager as `GH_TOKEN` with the right to delegate it to the boxes
//! the manager leads. The token goes straight to the server and is cleared from the field.
//!
//! The seam for "Sign in with GitHub" (OAuth device flow) is `Choice`: a third variant would make
//! the secret by the flow instead of by paste, and everything after the secret exists is shared.

use super::{BoxRef, Msg, State};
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
    Working,
    /// Given: the secret's name.
    Done(String),
    Failed(String),
}

#[derive(Default)]
pub struct GithubAccess {
    pub choice: Choice,
    /// The GitHub secrets the server holds: id and name.
    pub secrets: Vec<(String, String)>,
    pub secrets_read: bool,
    pub token: rune::TextEdit,
    pub progress: Progress,
    /// The secret was made and only giving it failed: retry binds it, never makes a second.
    made: Option<(String, String)>,
}

pub struct GithubReply {
    pub host: String,
    pub generation: u64,
    /// The secret, made or not, so a retry doesn't make another.
    pub made: Option<(String, String)>,
    pub result: Result<String>,
}

/// The routes a repository's secret may be sent on, as the server's structured routes.
pub fn routes(repo: &str) -> Vec<Value> {
    let repo = repo.trim().trim_matches('/');
    vec![
        json!({"hosts":["github.com"],"paths":[format!("/{repo}.git/**"), format!("/{repo}/**")]}),
        json!({"hosts":["api.github.com"],"paths":[format!("/repos/{repo}/**")]}),
        json!({"hosts":["api.github.com"],"paths":["/graphql"],"graphql":{"operations":["query"]}}),
    ]
}

/// `CreateSecretBody` without its `value` (which travels as the sensitive token): a `token` secret
/// held to the repository's routes, whose bindings never lapse.
pub fn secret_payload(repo: &str, name: &str) -> Value {
    json!({"name": name, "type": "token", "routes": routes(repo), "maxBindingTTLSeconds": NEVER_LAPSES})
}

/// `CreateSecretBindingBody` for the manager: `secret` is a name or ID, `use` delivers the sentinel in
/// `envVar`, and `delegate` lets the manager hand it to the boxes it leads. No `routes` (the secret's
/// own apply) and no `ttlSeconds` (the secret's limit applies).
pub fn bind_body(secret: &str, manager: &str) -> Value {
    json!({"secret": secret, "targetKind": "sandbox", "target": manager, "envVar": ENV, "use": true, "delegate": true})
}

/// `github-<owner>-<repo>`, safe as a secret name.
pub fn secret_name(repo: &str) -> String {
    let tail: String =
        repo.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' { c } else { '-' }).collect();
    format!("github-{}", tail.trim_matches('-'))
}

/// What the choice grants, in plain words.
pub fn grants(repo: &str, choice: &Choice, name: Option<&str>) -> String {
    match choice {
        Choice::None => "No GitHub access. It can use the Discobox API on the boxes it leads, and nothing else.".into(),
        Choice::Existing(_) => format!(
            "Gives it {} as {ENV}, only where that secret’s own routes allow. It can pass it on to the boxes it leads. The token never enters the box.",
            name.unwrap_or("that secret")
        ),
        Choice::Paste => format!(
            "Saves your token as {} and gives it {ENV}, to read and write {repo} only: git over HTTPS, the REST API, and GraphQL queries. It can pass it on to the boxes it leads, and keeps it until you remove it. The token never enters the box.",
            secret_name(repo)
        ),
    }
}

/// Is this server secret a GitHub one: named so, or sent to GitHub.
fn is_github(secret: &Value) -> bool {
    let named = secret["name"].as_str().is_some_and(|n| n.to_ascii_lowercase().contains("github"));
    let routed = secret["routes"].as_array().into_iter().flatten().any(|r| {
        r["hosts"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|h| h.ends_with("github.com"))
    });
    secret["id"].as_str().is_some() && (named || routed)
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
            Msg::GithubSecrets { host, generation, secrets }
        });
    }

    pub(super) fn apply_github_secrets(&mut self, host: &str, generation: u64, secrets: Vec<(String, String)>) {
        if self.host(host).is_some_and(|h| h.generation == generation) {
            self.shell.onboarding.github.secrets = secrets;
        }
    }

    /// Pick how the manager gets GitHub: `none`, `paste`, or a secret's id.
    pub fn choose_github(&mut self, choice: &str) {
        let g = &mut self.shell.onboarding.github;
        if matches!(g.progress, Progress::Working | Progress::Done(_)) {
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

    /// The manager exists: give it the GitHub access that was chosen. Also *Try again*.
    pub fn give_github_access(&mut self, manager: &BoxRef) {
        let o = &self.shell.onboarding;
        let Some(repo) = o.proposal.as_ref().map(|p| p.repo.clone()) else { return };
        let g = &o.github;
        if g.choice == Choice::None || matches!(g.progress, Progress::Working | Progress::Done(_)) {
            return;
        }
        let Some(h) = self.host(&manager.host).filter(|h| h.connection.is_connected()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, host, generation, box_id) = (h.client.clone(), h.id.clone(), h.generation, manager.id.clone());
        let choice = g.choice.clone();
        let made = g.made.clone();
        let existing = match &choice {
            Choice::Existing(id) => g.secrets.iter().find(|(s, _)| s == id).cloned(),
            _ => None,
        };
        let token = (choice == Choice::Paste && made.is_none())
            .then(|| Zeroizing::new(g.token.text.trim().to_owned()))
            .filter(|t| !t.is_empty());
        if choice == Choice::Paste && made.is_none() && token.is_none() {
            self.shell.onboarding.github.progress = Progress::Failed("Paste a GitHub token first.".into());
            return;
        }
        let g = &mut self.shell.onboarding.github;
        g.progress = Progress::Working;
        g.token.replace_text("");
        self.jobs.spawn(move || {
            let mut made = made;
            let result = (|| -> Result<String> {
                let (id, name) = match (existing, made.clone(), token) {
                    (Some(secret), _, _) | (_, Some(secret), _) => secret,
                    (None, None, Some(token)) => {
                        let name = secret_name(&repo);
                        let mut create = Request::new(Operation::CreateSecret).project(project.clone());
                        create.payload = Some(secret_payload(&repo, &name));
                        create.sensitive_value = Some(token);
                        let created: Value = serde_json::from_slice(&client.perform(&create)?).unwrap_or(Value::Null);
                        let id = created["id"].as_str().unwrap_or("").to_owned();
                        made = Some((id.clone(), name.clone()));
                        (id, name)
                    }
                    _ => return Err(crate::client::ClientError::new("Paste a GitHub token first.")),
                };
                let mut bind = Request::new(Operation::BindSecret).project(project);
                bind.payload = Some(bind_body(&id, &box_id));
                client.perform(&bind)?;
                Ok(name)
            })();
            Msg::GithubAccess(Box::new(GithubReply { host, generation, made, result }))
        });
    }

    pub(super) fn apply_github_access(&mut self, reply: GithubReply) {
        if self.host(&reply.host).is_none_or(|h| h.generation != reply.generation) {
            return;
        }
        let g = &mut self.shell.onboarding.github;
        g.made = reply.made.or(g.made.take());
        g.progress = match reply.result {
            Ok(name) => Progress::Done(name),
            Err(e) => Progress::Failed(format!(
                "The manager is created, but it couldn’t be given GitHub access. {}",
                e.message
            )),
        };
    }

    /// *Try again* on the access alone: the manager is made and stays.
    pub fn retry_github_access(&mut self) {
        if let Some(manager) = self.shell.onboarding.created.clone() {
            self.give_github_access(&manager);
        }
    }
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
        let mut body = secret_payload("acme/web", &secret_name("acme/web"));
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

    /// CreateSecretBindingBody (required: secret, targetKind; targetKind enum project|harnessConfig|
    /// sandbox; envVar pattern ^[A-Za-z_][A-Za-z0-9_]*$; `use` delivers the sentinel, `delegate` lets
    /// it be handed on; omitted ttlSeconds takes the secret's limit).
    #[test]
    fn binding_the_manager_matches_create_secret_binding_body() {
        let body = bind_body("github-acme-web", "sbx_manager");
        only(&body, CREATE_SECRET_BINDING_BODY, "CreateSecretBindingBody");
        assert!(body.get("secret").is_some() && body.get("targetKind").is_some());
        assert!(["project", "harnessConfig", "sandbox"].contains(&body["targetKind"].as_str().unwrap()));
        let env = body["envVar"].as_str().unwrap();
        assert!(env.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_'));
        assert!(env.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        assert_eq!((body["use"].as_bool(), body["delegate"].as_bool()), (Some(true), Some(true)));
        assert_eq!(body["target"], "sbx_manager");
        assert!(body.get("ttlSeconds").is_none(), "omitted takes the secret's limit, which never lapses");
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
}
