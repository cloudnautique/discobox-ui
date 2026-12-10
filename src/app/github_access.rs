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
/// How long the secret's bindings may last, so a manager that lives for weeks isn't cut off after
/// the server's one-hour default.
const BINDING_SECONDS: u64 = 30 * 24 * 3600;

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
            "Saves your token as {} and gives it {ENV}, to read and write {repo} only: git over HTTPS, the REST API, and GraphQL queries. It can pass it on to the boxes it leads, for up to 30 days. The token never enters the box.",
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
                        create.payload = Some(json!({
                            "name": name, "type": "token", "routes": routes(&repo),
                            "maxBindingTTLSeconds": BINDING_SECONDS,
                        }));
                        create.sensitive_value = Some(token);
                        let created: Value = serde_json::from_slice(&client.perform(&create)?).unwrap_or(Value::Null);
                        let id = created["id"].as_str().unwrap_or("").to_owned();
                        made = Some((id.clone(), name.clone()));
                        (id, name)
                    }
                    _ => return Err(crate::client::ClientError::new("Paste a GitHub token first.")),
                };
                let mut bind = Request::new(Operation::BindSecret).project(project);
                bind.payload = Some(
                    json!({"secretId": id, "targetKind": "sandbox", "target": box_id, "envVar": ENV, "delegate": true}),
                );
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
