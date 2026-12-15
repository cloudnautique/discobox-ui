use super::*;

/// Where the agent writes what it proposes, in its box.
pub const PROPOSALS: &str = "~/.discobox/proposals";

pub(super) const PROPOSAL_EVERY: f64 = 5.0;

/// How often step 2 reads the box's state again while it waits for the box to run.
pub(super) const REREAD_EVERY: f64 = 3.0;

/// A manager the agent proposes: the file `~/.discobox/proposals/<name>.json`. The agent writes it
/// as soon as it knows anything and keeps it up to date, so what is known so far shows in *So
/// far* before it is final.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposal {
    pub(crate) name: String,
    pub(crate) repo: String,
    pub(crate) job: String,
    /// Where the manager's configuration came from (`source`): the factory repo, or the person's
    /// fork of it.
    pub(crate) factory: String,
    /// Every repository it watches (the primary one first), as `owner/name`.
    pub(crate) watch: Vec<String>,
    /// The person's fork it pushes branches to, when its work goes through one: it watches the
    /// upstream and opens its pull requests there. Empty when it works on the repositories directly.
    pub(crate) fork: String,
    /// The manager's own configuration repository (`self`), which it also watches.
    pub(crate) config_repo: String,
    /// The agent says this is its final proposal (`"ready": true`), or it names the manager, the
    /// repository and the job, which is all *Create it* needs.
    pub(in crate::features::onboarding) ready: bool,
    /// How many policies the agent's `roles/manager-request.json` holds, of at most `POLICY_LIMIT`.
    pub(crate) policies: Option<u32>,
    /// Every file the agent changed in its copy (`files`), so the person sees what it touches.
    pub(crate) files: Vec<String>,
}

/// How much of the agent's words for the manager's name and standing job are kept: it wrote them,
/// and they are shown in a sheet, a box name and a prompt.
pub const NAME_LIMIT: usize = 64;

pub const JOB_LIMIT: usize = 400;

/// The most policies one access request may hold.
pub const POLICY_LIMIT: u32 = 32;

/// `owner/name` from what a person or agent wrote for a GitHub repository: a link, `git@…`, a
/// trailing `.git`. Anything that isn't one (`none`, a sentence, a path) is `None`, so it never
/// reaches a secret's routes.
pub fn slug(text: &str) -> Option<String> {
    let t = text.trim().trim_matches(['"', '\'', '`', ',', '.']);
    let t = t
        .strip_prefix("https://")
        .or_else(|| t.strip_prefix("http://"))
        .unwrap_or(t)
        .trim_start_matches("www.")
        .trim_start_matches("github.com/")
        .trim_start_matches("git@github.com:");
    let t = t.trim_end_matches('/').trim_end_matches(".git");
    let (owner, name) = t.split_once('/')?;
    let part = |p: &str| {
        !p.is_empty() && !p.starts_with('.') && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (part(owner) && part(name)).then(|| format!("{owner}/{name}"))
}

/// The public seed a manager starts from, as `owner/name`. The onboarding prompt tells the agent to
/// write `factory-demo` for it, with no owner, so that literal means the public one.
pub fn seed_slug(source: &str) -> Option<String> {
    let t = source.trim().trim_matches(['"', '\'', '`', ',', '.']);
    if t.eq_ignore_ascii_case("factory-demo") {
        return Some("discobox-ai/factory-demo".to_owned());
    }
    slug(t)
}

/// What a manager's box is created from, and what it falls back to when that can't be read.
pub fn source_choice(proposal: &Proposal) -> (Option<String>, Option<String>) {
    let seed = seed_slug(&proposal.factory);
    let own = Some(proposal.config_repo.clone()).filter(|c| !c.is_empty());
    (own.or_else(|| seed.clone()), seed)
}

impl Proposal {
    /// Reads what a real agent wrote. Agents wrap JSON in a Markdown fence, say `repository` for
    /// `repo` or `task` for `job`, write numbers and nulls where strings were asked for, and nest
    /// the proposal under a key, so none of that makes the file unreadable. Nothing known yet is
    /// `None`; a half-written file is `None` too, and the last good reading stays on screen.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim_start_matches('\u{feff}');
        let (start, end) = (text.find('{')?, text.rfind('}')?);
        let mut value: serde_json::Value = serde_json::from_str(text.get(start..=end)?).ok()?;
        // `{"proposal": {...}}` or `{"manager": {...}}`.
        for wrapper in ["proposal", "manager"] {
            if let Some(inner) = value.get(wrapper).filter(|v| v.is_object()).cloned() {
                value = inner;
            }
        }
        let object = value.as_object()?;
        let text_of = |keys: &[&str]| -> String {
            keys.iter()
                .find_map(|k| match object.get(*k)? {
                    serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
                    serde_json::Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .unwrap_or_default()
        };
        // What isn't a GitHub `owner/name` is kept only to say so, cleaned and cut short: it is the
        // agent's text, so it never reaches a card with control or bidi characters in it.
        let repo = text_of(&["repo", "repository", "project"]);
        let repo = slug(&repo).unwrap_or_else(|| crate::activity::clean_text(&repo, 100));
        let slug_of = |keys: &[&str]| slug(&text_of(keys)).unwrap_or_default();
        let mut watch: Vec<String> = Vec::new();
        for key in ["watch", "watches", "watching", "repos", "repositories"] {
            let Some(listed) = object.get(key) else { continue };
            let names: Vec<String> = match listed {
                serde_json::Value::Array(items) => items
                    .iter()
                    .filter_map(|item| match item {
                        serde_json::Value::String(s) => Some(s.clone()),
                        // factory-demo's `repos[]` entries are objects.
                        serde_json::Value::Object(o) => ["repo", "name", "full_name", "url"]
                            .iter()
                            .find_map(|k| o.get(*k).and_then(serde_json::Value::as_str))
                            .map(str::to_owned),
                        _ => None,
                    })
                    .collect(),
                serde_json::Value::String(list) => {
                    list.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).map(str::to_owned).collect()
                }
                _ => Vec::new(),
            };
            watch.extend(names);
        }
        let mut watch: Vec<String> = watch.iter().filter_map(|w| slug(w)).collect();
        if let Some(first) = slug(&repo) {
            watch.insert(0, first);
        }
        let mut seen = std::collections::HashSet::new();
        watch.retain(|w| seen.insert(w.to_lowercase()));
        // Only a watched repository is named when the agent gave no primary one.
        let repo = if repo.is_empty() { watch.first().cloned().unwrap_or_default() } else { repo };
        let mut found = Self {
            name: crate::activity::clean_text(&text_of(&["name", "manager", "title"]), NAME_LIMIT),
            repo,
            job: crate::activity::clean_text(&text_of(&["job", "task", "goal", "work", "description"]), JOB_LIMIT),
            factory: {
                let source = text_of(&["factory", "source", "template"]);
                slug(&source).unwrap_or_else(|| crate::activity::clean_text(&source, 100))
            },
            watch,
            fork: slug_of(&["fork", "fork_repo", "forkRepo"]),
            config_repo: slug_of(&["self", "config_repo", "configRepo", "config"]),
            ready: false,
            files: object
                .get("files")
                .and_then(serde_json::Value::as_array)
                .map(|a| a.iter().filter_map(|f| f.as_str().map(str::to_owned)).collect())
                .unwrap_or_default(),
            policies: object.get("policies").and_then(serde_json::Value::as_u64).and_then(|n| u32::try_from(n).ok()),
        };
        let said_ready = object.get("ready").or_else(|| object.get("final")).and_then(serde_json::Value::as_bool);
        found.ready = said_ready.unwrap_or(!found.name.is_empty() && !found.repo.is_empty() && !found.job.is_empty());
        (!found.name.is_empty()
            || !found.repo.is_empty()
            || !found.job.is_empty()
            || !found.factory.is_empty()
            || !found.config_repo.is_empty())
        .then_some(found)
    }

    /// The fields, for the diagnostics log.
    /// What was read, for the diagnostics log: which parts are there and how big, never their text
    /// (the agent wrote it, and the log is meant to be shared).
    pub fn describe(&self) -> String {
        format!(
            "name={} repo={} watch={} fork={} self={} source={} job_len={} ready={} can_create={}",
            !self.name.is_empty(),
            !self.repo.is_empty(),
            self.watch.len(),
            !self.fork.is_empty(),
            !self.config_repo.is_empty(),
            !self.factory.is_empty(),
            self.job.len(),
            self.ready,
            self.can_create()
        )
    }

    /// What the manager's work does with a fork, in the words both the card and the sheet use.
    /// It watches something besides the repository it works on (else *Works on* says it all).
    pub fn watches_more(&self) -> bool {
        self.watch.iter().any(|w| *w != self.repo)
    }

    pub fn fork_words(&self) -> String {
        if self.fork.is_empty() {
            "None: it works on the repositories directly".to_owned()
        } else {
            format!("{}: it pushes branches there and opens pull requests upstream", self.fork)
        }
    }

    /// *Create it* needs the manager named and the repository it works on.
    pub fn can_create(&self) -> bool {
        // The repository must be GitHub's `owner/name`, and a source, if named, one the manager
        // can start from: what the agent wrote that is neither is shown cleaned and refused.
        self.ready
            && !self.name.is_empty()
            && slug(&self.repo).as_deref() == Some(self.repo.as_str())
            && (self.factory.is_empty() || seed_slug(&self.factory).is_some())
    }
}

/// What the agent drafted for the manager's configuration, read-only here: the agent is the only
/// one that edits `manager.yaml`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drafts {
    /// `~/.discobox/proposals/manager.yaml`.
    pub(crate) yaml: Option<String>,
    /// `~/.discobox/proposals/manager.diff`: the draft against the repository's own `manager.yaml`,
    /// written when the agent is about to create the manager.
    pub(crate) diff: Option<String>,
}

pub struct ProposalReply {
    pub(super) target: BoxRef,
    pub(super) generation: u64,
    /// The conversation it was asked for (`Onboarding::attempt`).
    pub(super) attempt: u64,
    pub(super) result: Result<(Option<Proposal>, String, Drafts)>,
}

/// The newest proposal in the agent's folder that reads. A file that doesn't yet (half written) is
/// passed over for an older one that does.
pub(super) async fn read_proposal(access: Access) -> Result<(Option<Proposal>, String, Drafts)> {
    let all = crate::features::managers::files::list(&access, PROPOSALS).await?;
    let mut drafts = Drafts::default();
    for (name, slot) in [("manager.yaml", &mut drafts.yaml), ("manager.diff", &mut drafts.diff)] {
        if let Some(file) = all.iter().find(|f| f.name == name) {
            let text = crate::features::managers::files::prefix(&access, &file.path, 24_000).await?;
            *slot = Some(text).filter(|t| !t.trim().is_empty());
        }
    }
    let mut files = all;
    files.retain(|f| f.name.ends_with(".json"));
    files.sort_by(|a, b| {
        b.modified.partial_cmp(&a.modified).unwrap_or(std::cmp::Ordering::Equal).then_with(|| b.name.cmp(&a.name))
    });
    let mut trail = format!(
        "{PROPOSALS}: {} json file(s) [{}]",
        files.len(),
        files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ")
    );
    for file in files.iter().take(5) {
        let text = crate::features::managers::files::prefix(&access, &file.path, 16_000).await?;
        if let Some(found) = Proposal::parse(&text) {
            trail.push_str(&format!("; {} parsed: {}", file.name, found.describe()));
            return Ok((Some(found), trail, drafts));
        }
        // Only that it didn't parse and how big it was: what it says is the agent's, not the log's.
        trail.push_str(&format!("; {} did not parse ({} bytes)", file.name, text.len()));
    }
    Ok((None, trail, drafts))
}

impl Onboarding {
    /// The proposal the agent marked ready and nobody has created yet, as one string.
    pub(super) fn ready_signature(&self, v: &View) -> Option<String> {
        if self.agent_creates(v) {
            return None;
        }
        let p = self.proposal.as_ref().filter(|p| p.can_create())?;
        let agent = self.agent.as_ref().filter(|_| self.created.is_none())?;
        // Structural (a JSON array, nested for lists): no choice of text can move a separator and
        // make two proposals alike (cx3:t7). It names the box that wrote it and the server and
        // project it would be made on, as well as every field the sheet shows.
        let (server, project) = v
            .host(&agent.host)
            .map(|h| (h.server_key(), h.project_id().unwrap_or_default().to_owned()))
            .unwrap_or_default();
        serde_json::to_string(&serde_json::json!([
            agent.host,
            agent.id,
            server,
            project,
            p.name,
            p.repo,
            p.job,
            p.factory,
            p.watch,
            p.fork,
            p.config_repo,
            p.files,
            p.policies,
        ]))
        .ok()
    }

    /// A ready proposal waiting on the person, with the box it came from: under *Needs you* while
    /// its sheet is closed.
    pub fn waiting(&self, v: &View) -> Option<(BoxRef, String)> {
        self.ready_signature(v)?;
        (!self.sheet && !self.creating)
            .then(|| (self.agent.clone().unwrap(), self.proposal.as_ref().unwrap().name.clone()))
    }

    /// *Review* on the *Manager proposal ready* item reopens the sheet.
    pub fn review(&mut self, v: &View) {
        if self.ready_signature(v).is_some() {
            self.open_sheet(v.now);
        }
    }

    /// *Not now*: the sheet closes and the proposal waits under *Needs you*.
    pub fn dismiss_sheet(&mut self) {
        if !self.creating {
            self.sheet = false;
        }
    }

    pub(super) fn apply_proposal(&mut self, cx: &mut Cx, reply: ProposalReply) {
        // The reply settles the read it answers, whether or not it is still wanted.
        if self.proposal_reading == Some((reply.target.clone(), reply.generation, reply.attempt)) {
            self.proposal_reading = None;
        }
        let current = cx.host(&reply.target.host).map(|h| h.generation());
        if current != Some(reply.generation) {
            return;
        }
        // An answer for a conversation that has been left (another box, another computer, another
        // attempt) is not this one's.
        if self.owner.as_ref() != Some(&reply.target) || self.attempt != reply.attempt {
            return;
        }
        // A file that isn't a proposal yet (half written) leaves what was shown.
        match reply.result {
            Ok((found, trail, drafts)) => {
                // A read that finds no draft leaves the one on screen, like a half-written proposal.
                self.drafts = Drafts {
                    yaml: drafts.yaml.or(self.drafts.yaml.take()),
                    diff: drafts.diff.or(self.drafts.diff.take()),
                };
                crate::diag::log_changed("proposal.read", "proposal", format!("read on {}: {trail}", reply.target.id));
                let next = found.or_else(|| self.proposal.clone());
                // A failure belongs to the proposal it was made for: a changed one starts clean.
                if self.proposal != next {
                    self.create_error = None;
                }
                self.proposal = next;
                if let Some(reach) = self.reach() {
                    cx.emit(Effect::Github(Command::RetireStale(reach)));
                }
            }
            Err(e) => crate::diag::log_changed(
                "proposal.read",
                "proposal",
                format!("read on {} failed: {}", reply.target.id, e.message),
            ),
        }
    }
}
