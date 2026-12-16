//! GitHub access for the manager onboarding creates (SPEC §11, "Its access").
//!
//! The person picks a GitHub secret the server already holds, or pastes a token. A pasted token
//! becomes a `token` secret named `github-<owner>-<repo>`, held to the one repository, and either
//! kind is then given to the new manager as `GH_TOKEN` with the right to delegate it to the boxes
//! the manager leads. The token goes straight to the server and is cleared from the field.
//!
//! The seam for "Sign in with GitHub" (OAuth device flow) is `Choice`: a third variant would make
//! the secret by the flow instead of by paste, and everything after the secret exists is shared.

use super::{Github, GithubAction, GithubMsg};
use crate::api::{Api, NewBox};
use crate::app::Msg;
use crate::client::Result;
use crate::cx::Cx;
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
    pub(in crate::features::github) read: Vec<String>,
    /// Read and write: git push, and every REST call.
    pub(in crate::features::github) write: Vec<String>,
    /// Pull requests (and comments on them) opened here, without any other write.
    pub(in crate::features::github) pull_requests: Vec<String>,
}

impl Reach {
    /// From a proposal. Through a fork the watched repositories are upstreams: read, and a pull
    /// request opened on them; the fork and the configuration repository are pushed to. With no
    /// fork the manager works on the watched repositories themselves.
    pub fn of(p: &crate::features::onboarding::Proposal) -> Self {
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
        Choice::None => "No GitHub access. It can use the Discobox API on the tasks it leads, and nothing else.".into(),
        Choice::Existing(_) => format!(
            "Gives it {} as {ENV}, only where that secret’s own routes allow. It can pass it on to the tasks it leads. The token never enters the task.",
            name.unwrap_or("that secret")
        ),
        Choice::Paste => format!(
            "Saves your token as {} and gives it {ENV}, to {}, and GraphQL queries. It can pass it on to the tasks it leads, and keeps it until you remove it. The token never enters the task.",
            secret_name(repo),
            if reach.is_empty() { "reach nothing yet".to_owned() } else { reach_words(reach) }
        ),
    }
}

/// Is this server secret a GitHub one: sent to GitHub's own hosts, or (with no routes to say
/// otherwise) named `github-…`. A name that only contains "github", or a host that only ends in
/// it, is not enough: such a secret could be sent anywhere.
pub fn is_github(secret: &Value) -> bool {
    let has_routes = secret["routes"].as_array().is_some_and(|r| !r.is_empty());
    let named = secret["name"].as_str().is_some_and(|n| n.to_ascii_lowercase().starts_with("github-"));
    secret["id"].as_str().is_some() && (super::accounts::reaches_github(secret) || (named && !has_routes))
}

/// What another feature asks of the GitHub access flow, applied in the order it was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// A conversation on this computer begins.
    Begin(String),
    /// The conversation starts clean.
    Reset,
    /// The proposal now on screen has this reach.
    RetireStale(Reach),
    /// The manager was made with its binding.
    Bound,
    /// A create for the conversation answered.
    Created { made: Option<(String, String)>, reach: Reach, wanted: Option<Reach>, left_behind: Vec<(String, String)> },
}

impl Github {
    /// Returns what to tell the person when the command left a secret behind (N6).
    pub fn apply(&mut self, command: Command) -> Option<String> {
        let leaving = matches!(command, Command::Begin(_) | Command::Reset).then(|| self.left_note()).flatten();
        match command {
            Command::Begin(host) => self.begin(&host),
            Command::Reset => self.reset(),
            Command::RetireStale(reach) => self.retire_stale(&reach),
            Command::Bound => self.bound(),
            Command::Created { made, reach, wanted, left_behind } => self.created(made, reach, wanted, &left_behind),
        }
        leaving
    }

    /// The secrets made from a pasted token that nothing will use any more: the ones set aside
    /// because the proposal changed, and the one a failed create left (unless a manager has it).
    /// They stay in Credentials, so the person is told rather than the app deleting them.
    fn left_note(&self) -> Option<String> {
        let mut names: Vec<&str> = self.stale.iter().map(|(_, n)| n.as_str()).collect();
        if !matches!(self.progress, Progress::Done(_)) {
            names.extend(self.made.iter().map(|(_, n)| n.as_str()));
        }
        match names.as_slice() {
            [] => None,
            [one] => Some(format!(
                "The GitHub secret {one}, made from the token you pasted, is still in Credentials. Delete it there if you don’t need it."
            )),
            many => Some(format!(
                "The GitHub secrets {}, made from the token you pasted, are still in Credentials. Delete them there if you don’t need them.",
                many.join(", ")
            )),
        }
    }

    /// A conversation begins (another box, or the first): nothing is carried over, and answers
    /// still on their way for an earlier one are stale.
    pub fn begin(&mut self, host: &str) {
        self.reset();
        self.attempts.begin();
        self.target = Some(host.to_owned());
    }

    /// The conversation starts clean: the choice, the secrets read and what was made are gone.
    pub fn reset(&mut self) {
        let (attempts, target) = (self.attempts, self.target.take());
        *self = Github { attempts, target, ..Github::default() };
    }

    pub fn act(&mut self, cx: &mut Cx, action: GithubAction, agent_host: Option<&str>) {
        match action {
            GithubAction::Choose { choice } => {
                let was_paste = self.choice == Choice::Paste;
                self.choose(&choice);
                if was_paste && self.choice != Choice::Paste {
                    cx.notice_opt(self.left_note(), true);
                }
            }
            GithubAction::Discard { id } => self.discard(cx, agent_host, &id),
        }
    }

    pub fn update(&mut self, cx: &mut Cx, message: GithubMsg) {
        let current = |scope: &crate::jobs::Scope| {
            cx.hosts().iter().any(|h| h.id() == scope.host && h.generation() == scope.generation)
        };
        match message {
            GithubMsg::Secrets(answer) => {
                if let Some((scope, secrets)) = self.attempts.accept(answer)
                    && self.is_target(&scope.host)
                {
                    if current(&scope) {
                        self.secrets = secrets;
                    } else {
                        // The connection it was read on was replaced: read again on this one.
                        self.secrets_read = false;
                    }
                }
            }
            GithubMsg::Discarded(answer) => {
                let Some((scope, result)) = self.attempts.accept(answer) else { return };
                if !self.is_target(&scope.host) {
                    return;
                }
                // Whichever connection brings the news, the delete is over; if the server did it,
                // the secret is gone and must not stay listed (rule 1).
                self.discarding = false;
                match result {
                    Ok(()) => {
                        self.made = None;
                        if !current(&scope) {
                            self.secrets_read = false;
                        }
                    }
                    Err(e) => self.discard_error = Some(format!("Couldn’t delete the saved secret. {}", e.message)),
                }
            }
        }
    }

    /// Whether an answer from `host` is for the computer of the conversation on screen.
    fn is_target(&self, host: &str) -> bool {
        self.target.as_deref() == Some(host)
    }

    /// Read the GitHub secrets the server holds, once per visit to the step.
    pub fn read_secrets(&mut self, cx: &mut Cx, agent_host: Option<&str>) {
        if self.secrets_read {
            return;
        }
        let Some((api, scope)) = agent_host.and_then(|h| cx.api(h)) else { return };
        self.secrets_read = true;
        cx.spawn_scoped(
            scope,
            self.attempts.current(),
            move || {
                api.secrets()
                    .list()
                    .map(|all| {
                        all.iter()
                            .filter(|s| is_github(s.json()))
                            .map(|s| (s.id().to_owned(), s.name().to_owned()))
                            .collect()
                    })
                    .unwrap_or_default()
            },
            |s| Msg::Github(GithubMsg::Secrets(s)),
        );
    }

    /// Pick how the manager gets GitHub: `none`, `paste`, or a secret's id.
    fn choose(&mut self, choice: &str) {
        if matches!(self.progress, Progress::Done(_)) {
            return;
        }
        self.choice = match choice {
            "none" | "" => Choice::None,
            "paste" => Choice::Paste,
            id if self.secrets.iter().any(|(s, _)| s == id) => Choice::Existing(id.to_owned()),
            _ => return,
        };
        self.progress = Progress::Idle;
    }

    /// Whether *Create it* must wait for a token the person chose to paste.
    pub fn needs_token(&self) -> bool {
        self.choice == Choice::Paste && self.made.is_none() && self.token.text.trim().is_empty()
    }

    /// The proposal now on screen has this reach. A secret made for another reach no longer matches
    /// what the card says, so it is set aside rather than reused.
    pub fn retire_stale(&mut self, wanted: &Reach) {
        if self.made.is_some() && self.made_for.as_ref() != Some(wanted) {
            self.stale.extend(self.made.take());
            self.made_for = None;
        }
    }

    /// Whether the secret made from a pasted token was routed for the reach of the proposal now on
    /// screen (`wanted`). A secret made for any other reach is never bound.
    fn made_secret_fits(&self, wanted: Option<&Reach>) -> bool {
        match (&self.made_for, wanted) {
            (Some(made), Some(wanted)) => made == wanted,
            (None, _) => false,
            (Some(_), None) => true,
        }
    }

    /// What *Create it* will bind, read from the choice. `None`: a token is wanted and not there.
    pub fn plan(&self, wanted: Option<&Reach>) -> Option<Plan> {
        match &self.choice {
            Choice::None => Some(Plan::Nothing),
            Choice::Existing(id) => {
                self.secrets.iter().find(|(s, _)| s == id).map(|(id, name)| Plan::Secret(id.clone(), name.clone()))
            }
            Choice::Paste => match self.made.as_ref().filter(|_| self.made_secret_fits(wanted)) {
                Some((id, name)) => Some(Plan::Secret(id.clone(), name.clone())),
                None => Some(self.token.text.trim().to_owned()).filter(|t| !t.is_empty()).map(|t| {
                    match self.stale.is_empty() {
                        false => {
                            Plan::Replace(self.stale.iter().map(|(id, _)| id.clone()).collect(), Zeroizing::new(t))
                        }
                        true => Plan::Token(Zeroizing::new(t)),
                    }
                }),
            },
        }
    }

    /// The manager was made with its GitHub binding: say which secret.
    pub fn bound(&mut self) {
        let name = match &self.choice {
            Choice::None => return,
            Choice::Existing(id) => self.secrets.iter().find(|(s, _)| s == id).map(|(_, n)| n.clone()),
            Choice::Paste => self.made.as_ref().map(|(_, n)| n.clone()),
        };
        self.progress = Progress::Done(name.unwrap_or_default());
    }

    /// A create for this conversation answered. `made` is the secret it made from the pasted token
    /// (a retry reuses it only if the proposal on screen still has the `reach` it was made for; one
    /// that changed while the create ran has already retired its secrets, so this one is set aside
    /// to be replaced, never bound), and `left_behind` the earlier secrets it could not delete.
    pub fn created(
        &mut self,
        made: Option<(String, String)>,
        reach: Reach,
        wanted: Option<Reach>,
        left_behind: &[(String, String)],
    ) {
        if let Some(made) = made {
            // The secrets it replaced are gone, except those that could not be deleted: they stay
            // on record to be retried, whatever is retired after them.
            self.stale.retain(|(id, _)| left_behind.iter().any(|(left, _)| left == id));
            if wanted.is_none_or(|w| w == reach) {
                self.made = Some(made);
                self.made_for = Some(reach);
            } else {
                self.made = None;
                self.made_for = None;
                self.stale.push(made);
            }
            self.token.replace_text("");
        }
        let kept: Vec<String> = self
            .stale
            .iter()
            .filter_map(|(id, name)| left_behind.iter().find(|(l, _)| l == id).map(|(_, why)| format!("{name}. {why}")))
            .collect();
        if let Some(first) = kept.first() {
            self.discard_error =
                Some(format!("Couldn’t delete the earlier GitHub secret {first} It is still on the server."));
        }
    }

    /// Delete the secret made from the pasted token, after a create that failed. The token is gone
    /// with it, so *Create it* asks for one again.
    fn discard(&mut self, cx: &mut Cx, agent_host: Option<&str>, id: &str) {
        // Only the secret the button named: a different saved secret is not deleted by a press
        // drawn for an earlier one (cx4 additional P3).
        let (Some((secret, _)), false) = (self.made.clone().filter(|(made, _)| made == id), self.discarding) else {
            return;
        };
        let Some((api, scope)) = agent_host.and_then(|h| cx.api(h)) else { return };
        self.discarding = true;
        self.discard_error = None;
        cx.spawn_scoped(
            scope,
            self.attempts.current(),
            move || api.secrets().delete(&secret).map_err(crate::client::ClientError::from),
            |s| Msg::Github(GithubMsg::Discarded(s)),
        );
    }
}

/// What `create_with_access` made: the secret from a pasted token (id, name), which secrets it
/// replaced could not be deleted (id, why), and the create's answer.
pub type CreateOutcome = (Option<(String, String)>, Vec<(String, String)>, Result<crate::model::Sandbox>);

/// Makes the manager's box, with the GitHub secret bound in the same transaction
/// (`CreateSandboxBody.bindings`), after making the secret from a pasted token. Returns the secret
/// that was made, so a failed create can keep or delete it, and the create's answer.
pub fn create_with_access(api: &Api, repo: &str, reach: &Reach, mut new: NewBox, plan: Plan) -> CreateOutcome {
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
                        if let Err(e) = api.secrets().delete(&old)
                            && e.status() != Some(404)
                        {
                            left_behind.push((old, e.message().to_owned()));
                        }
                    }
                    token
                }
                Plan::Token(token) => token,
                _ => unreachable!("matched above"),
            };
            let name = secret_name(repo);
            let id = match api.secrets().create(secret_payload(reach, &name), token) {
                Ok(id) => id,
                Err(e) => {
                    return (
                        None,
                        left_behind,
                        Err(crate::client::ClientError::new(format!(
                            "Couldn’t save the GitHub token. {}",
                            e.message()
                        ))),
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
    new.payload = secret.map(|secret| json!({ "bindings": [binding_input(&secret)] }));
    (made, left_behind, api.boxes().create(new).map_err(crate::client::ClientError::from))
}
