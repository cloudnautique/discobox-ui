//! Onboarding (docs/design/new-shell/SPEC.md §10 and §11): step 1 picks a harness, signs it in
//! and checks that it runs; step 2 is the conversation with it, in a box of its own. Nothing here
//! is a form: the harness is the first thing, and everything after it is the agent's.

use super::shell::{HarnessConfig, Page};
use super::{BoxRef, Host, Msg, State};
use crate::api::{Api, NewBox};
use crate::client::{Operation, Request, Result};
use crate::files::transfer::Access;
use crate::model::Sandbox;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Where the agent writes what it proposes, in its box.
pub const PROPOSALS: &str = "~/.discobox/proposals";
const PROPOSAL_EVERY: f64 = 5.0;
/// How often step 2 reads the box's state again while it waits for the box to run.
const REREAD_EVERY: f64 = 3.0;

/// A manager the agent proposes: the file `~/.discobox/proposals/<name>.json`. The agent writes it
/// as soon as it knows anything and keeps it up to date, so what is known so far shows in *So
/// far* before it is final.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposal {
    pub name: String,
    pub repo: String,
    pub job: String,
    /// Where the manager's configuration came from (`source`): the factory repo, or the person's
    /// fork of it.
    pub factory: String,
    /// Every repository it watches (the primary one first), as `owner/name`.
    pub watch: Vec<String>,
    /// The person's fork it pushes branches to, when its work goes through one: it watches the
    /// upstream and opens its pull requests there. Empty when it works on the repositories directly.
    pub fork: String,
    /// The manager's own configuration repository (`self`), which it also watches.
    pub config_repo: String,
    /// The agent says this is its final proposal (`"ready": true`), or it names the manager, the
    /// repository and the job, which is all *Create it* needs.
    pub ready: bool,
    /// How many policies the agent's `roles/manager-request.json` holds, of at most `POLICY_LIMIT`.
    pub policies: Option<u32>,
    /// Every file the agent changed in its copy (`files`), so the person sees what it touches.
    pub files: Vec<String>,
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
        let repo = text_of(&["repo", "repository", "project"]);
        let repo = slug(&repo).unwrap_or(repo);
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
                slug(&source).unwrap_or(source)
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
        self.ready && !self.name.is_empty() && !self.repo.is_empty()
    }
}

/// What the agent drafted for the manager's configuration, read-only here: the agent is the only
/// one that edits `manager.yaml`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drafts {
    /// `~/.discobox/proposals/manager.yaml`.
    pub yaml: Option<String>,
    /// `~/.discobox/proposals/manager.diff`: the draft against the repository's own `manager.yaml`,
    /// written when the agent is about to create the manager.
    pub diff: Option<String>,
}

pub struct ProposalReply {
    target: BoxRef,
    generation: u64,
    /// The conversation it was asked for (`Onboarding::attempt`).
    attempt: u64,
    result: Result<(Option<Proposal>, String, Drafts)>,
}

/// The agent's edited files, read out of the Getting started box before it is archived, waiting
/// for the manager to run so they can be copied in. Both ways of making a manager end with them.
///
/// The files sit in a private temporary folder that goes away when the last copy of this value is
/// dropped, whichever way the copy ended (or never started).
#[derive(Clone, Debug)]
pub struct Staged {
    dir: Arc<std::sync::Mutex<Option<tempfile::TempDir>>>,
    path: std::path::PathBuf,
    /// Relative paths, in the layout of the manager's repository.
    pub files: Vec<String>,
}

impl Staged {
    pub fn new(dir: tempfile::TempDir, files: Vec<String>) -> Self {
        let path = dir.path().to_path_buf();
        Self { dir: Arc::new(std::sync::Mutex::new(Some(dir))), path, files }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Stops the folder removing itself, for files the person still needs: a copy that failed.
    pub fn keep(&self) -> std::path::PathBuf {
        if let Some(dir) = self.dir.lock().ok().and_then(|mut d| d.take()) {
            return dir.keep();
        }
        self.path.clone()
    }
}

impl PartialEq for Staged {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path && self.files == other.files
    }
}

pub struct FilesReply {
    host: String,
    generation: u64,
    /// The manager the upload was for, the conversation that made it, and the files, so the
    /// answer lands only there, and a failed upload for a conversation that was left keeps them.
    manager: BoxRef,
    attempt: u64,
    staged: Staged,
    result: Result<usize>,
}

pub struct CreatedReply {
    host: String,
    generation: u64,
    /// The conversation the create was made from, and the proposal it approved.
    source: Source,
    proposal: Proposal,
    staged: Option<Staged>,
    /// The GitHub secret made from a pasted token, id and name.
    made: Option<(String, String)>,
    /// Why the secret this one replaced could not be deleted, when it couldn't.
    left_behind: Vec<(String, String)>,
    result: Result<Sandbox>,
}

/// Naming and tagging a box after the server made it, and whose it is.
pub struct MetaReply {
    host: String,
    generation: u64,
    target: BoxRef,
    /// Set for the manager's box: the conversation that made it.
    manager: Option<Source>,
    result: Result<()>,
}

/// The Getting started conversation a create belongs to: its box, whether the box was only
/// adopted by name, and which attempt of the conversation it was. Work that outlives a switch of
/// computer or box finishes against this, never against whatever is current.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    agent: BoxRef,
    adopted: bool,
    attempt: u64,
}

/// A box the server made that still needs its name and tags.
#[derive(Clone)]
pub struct MetaPending {
    source: Source,
    target: BoxRef,
    name: String,
    tags: BTreeMap<String, String>,
}

/// What *Create it* grants the manager, in the words the card shows: it is the `discoboxApi` flag
/// on the create request, which lets the box call the Discobox API on the boxes it leads and no
/// others. The request names no secrets to delegate, so it gets none; a secret is shared only when
/// the person picks it.
pub const ACCESS: &str = "Discobox API access, on the boxes it leads only. No secrets are shared unless you pick them.";

/// The tag on the onboarding box.
pub const TAG: &str = "onboarding";

/// What the onboarding box's agent is first asked (§11). The app can't read the chat, so the agent
/// reports by writing a file: what it writes, where, and in what shape is all here, because a real
/// agent does only what it is told.
pub const PROMPT: &str = "You are helping the person set up a Discobox manager: a long-lived agent that watches and works on \
GitHub repositories. Have a short, friendly conversation, one question at a time, and wait for each answer.\n\
1. Ask which repositories the manager should watch and work on (owner/name; one or several).\n\
2. Ask whether its work should go through a fork: it would watch the upstream, push its branches to the person's \
fork, and open pull requests upstream. If yes, ask which fork (owner/name), or offer to make one. If no, it works on \
the repositories directly.\n\
3. Ask where the manager keeps its own configuration: a fork of discobox-ai/factory-demo (which has a manager.json \
with `self`, `upstream` and `repos`), or a new private repository. The manager watches that repository too. Ask for \
its name (owner/name), and whether it starts from factory-demo or from a fork of it.\n\
4. Ask for the access this needs by requesting a credential with `discobox-access request`; only the person can \
answer it. Read on the watched upstreams, push on the fork and the configuration repository.\n\
5. Ask what standing job they want the manager to do.\n\
6. Propose a manager.\n\
Report your progress to Discobox, which cannot read this chat, by writing the file \
~/.discobox/proposals/proposal.json (create the folder if needed). Write it as soon as you know the first repository, \
and rewrite the whole file each time you learn more, so it always holds everything known so far. It is one JSON \
object and nothing else (no Markdown fence, no comments): {\"name\": \"a short name for the manager\", \"repo\": \
\"owner/name of the main repository\", \"watch\": [\"owner/name\", \"...every repository it watches\"], \"fork\": \
\"owner/name of the fork its work goes through, or an empty string\", \"self\": \"owner/name of the manager's own \
configuration repository, or an empty string\", \"source\": \"factory-demo, or the owner/name of the fork it starts \
from, or an empty string\", \"job\": \"its standing job in one sentence\", \"ready\": false}. \
Leave out what you don't know yet. When the person has agreed in this chat, write the final file with \"ready\": true \
and tell them: \"Discobox has opened a confirmation; click Create it there. I'll be wound down afterwards.\" \
If you changed files in a copy of discobox-ai/manager for the manager, put each under ~/.discobox/proposals/files/ with its path in the repository and list the paths in proposal.json as \"files\": [...]; Discobox copies them into the manager it creates. \
You can't create boxes or grant access: Discobox creates the manager the person confirms, as them.";

/// A path the agent listed, only when it stays inside the repository.
///
/// The agent's box is Linux and its paths use `/`, but they are joined onto a folder on *this*
/// computer, so anything this platform would read as more than a plain name is refused: a
/// backslash or a drive (`C:`) on Windows, a NUL or control character anywhere, and any component
/// that is not an ordinary file name once the platform has parsed the path.
fn safe_relative(path: &str) -> Option<&str> {
    copy_problem(path).is_none().then(|| path.trim().trim_start_matches("./"))
}

/// Why a file the agent edited is not copied to the manager's repository, in words that follow
/// the path: it isn't a plain path inside it, or it is in a place that can run or rewrite things
/// behind the person's back (`.git`, where hooks and the repository's own settings live, and
/// `.github/workflows`, which GitHub runs with the repository's secrets).
pub fn copy_problem(path: &str) -> Option<&'static str> {
    use std::path::Component;
    let p = path.trim().trim_start_matches("./");
    let plain = !p.is_empty()
        && !p.starts_with('/')
        && !p.chars().any(|c| c.is_control() || c == '\\' || c == ':')
        && p.split('/').all(|c| !c.is_empty() && c != ".." && c != ".")
        && std::path::Path::new(p).components().all(|c| matches!(c, Component::Normal(_)));
    if !plain {
        return Some("is not a plain path inside the repository.");
    }
    let parts: Vec<String> = p.split('/').map(str::to_ascii_lowercase).collect();
    if parts.iter().any(|c| c == ".git") {
        return Some("is inside .git, which Discobox never writes to.");
    }
    if parts.windows(2).any(|w| w[0] == ".github" && w[1] == "workflows") {
        return Some("is a GitHub workflow, which Discobox doesn’t copy: it would run with the repository’s secrets.");
    }
    None
}

/// Reads the agent's edited files out of its box into a local folder, keeping their layout.
///
/// Every file the proposal lists is copied whole, byte for byte; if any can't be (it isn't a plain
/// path, can't be read, changed while it was read, or isn't a regular file) the whole staging
/// fails with the name of that file, so a manager is never made from a partial or altered set.
async fn stage_files(access: Access, files: &[String]) -> Result<Option<Staged>> {
    use crate::client::ClientError;
    use crate::client::files::{FileOp, FileReply};
    let dir = stage_dir()?;
    let mut kept = Vec::new();
    for listed in files {
        let name = safe_relative(listed).ok_or_else(|| {
            ClientError::new(format!(
                "{} {}",
                crate::activity::clean_text(listed, 120),
                copy_problem(listed).unwrap_or("is not a plain path inside the repository.")
            ))
        })?;
        let fail = |why: &str| ClientError::new(format!("Couldn’t read {name} from the Getting started box: {why}"));
        let remote = format!("{FILES_DIR}/{name}");
        let FileReply::Metadata(Some(before)) =
            access.request(&remote, FileOp::Stat).await.map_err(|e| fail(&e.message))?
        else {
            return Err(fail("it isn’t there."));
        };
        if before.kind != "file" {
            return Err(fail("it isn’t a regular file."));
        }
        let local = dir.path().join(name);
        if let Some(parent) = local.parent() {
            std::fs::create_dir_all(parent).map_err(|e| fail(&e.to_string()))?;
        }
        let reply = access
            .request(&remote, FileOp::Download { dest: local.clone(), limit: None })
            .await
            .map_err(|e| fail(&e.message))?;
        let FileReply::Bytes(count) = reply else { return Err(fail("the download wasn’t confirmed.")) };
        let after = match access.request(&remote, FileOp::Stat).await.map_err(|e| fail(&e.message))? {
            FileReply::Metadata(entry) => entry,
            _ => None,
        };
        if count != before.size || after.is_none_or(|a| a.version != before.version || a.kind != "file") {
            return Err(fail("it changed while it was being read."));
        }
        kept.push(name.to_owned());
    }
    Ok((!kept.is_empty()).then(|| Staged::new(dir, kept)))
}

/// A fresh folder only this user can open, with a name nobody can predict, that removes itself
/// when dropped.
fn stage_dir() -> Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("discobox-onboarding-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    builder.tempdir().map_err(|e| crate::client::ClientError::new(e.to_string()))
}

/// Where the manager's source is checked out: the directory the box recorded for it, else the one
/// the source layer would have chosen for the repository's URL (a lowercase slug, so a repository
/// named `Manager_Config` is `/workspace/manager-config`), else `/workspace/manager`.
pub(crate) fn checkout_dir(recorded: Option<&serde_json::Value>, url: Option<&str>) -> String {
    let recorded = recorded
        .and_then(|s| s["destination"]["directory"].as_str())
        .filter(|d| d.starts_with("/workspace/") && !d.contains("..") && !d.ends_with('/'));
    if let Some(dir) = recorded {
        return dir.to_owned();
    }
    let url = url.map(|u| u.trim_end_matches('/')).filter(|u| !u.is_empty());
    match url {
        Some(url) => crate::client::source::Repository { url: url.to_owned(), reference: None, path: None }.directory(),
        None => "/workspace/manager".to_owned(),
    }
}

/// Puts each staged file at its path in the manager's workspace, replacing what is there.
async fn upload_staged(access: Access, staged: &Staged, checkout: &str) -> Result<usize> {
    let mut n = 0;
    for file in &staged.files {
        let local = staged.path().join(file);
        let remote_dir = match file.rsplit_once('/') {
            Some((dir, _)) => format!("{checkout}/{dir}"),
            None => checkout.to_owned(),
        };
        access.upload(vec![local], &remote_dir, true).await?;
        n += 1;
    }
    Ok(n)
}

/// True when a refusal is about the Discobox API flag.
fn refuses_api(message: &str) -> bool {
    let m = message.to_lowercase();
    m.contains("discoboxapi") || m.contains("discobox api") || m.contains("api access")
}

/// What the onboarding box's agent is asked when it may create boxes itself (`discoboxApi`): it
/// sets the manager up and makes it, and Discobox only shows what it drafted. The calls are all
/// here because a real agent does only what it is told. Upstream is `discobox-ai/manager`.
pub const AGENT_PROMPT: &str = "You are helping the person set up a Discobox manager. A manager is a long-lived agent \
that watches GitHub repositories and runs worker boxes. It is a box whose source is its OWN COPY of \
https://github.com/discobox-ai/manager (read its README.md, manager.yaml, roles/README.md and \
.agents/skills/start/SKILL.md first), with the person's own manager.yaml. Have a short, friendly conversation, one \
question at a time, and wait for each answer. Ask, in this order, offering sensible defaults from the upstream \
manager.yaml:\n\
1. What to call this manager. Its repository is <owner>/manager-<name> (ask for the GitHub owner; the name is lowercase \
letters, digits and dashes). It is a copy, not a GitHub fork, because an account holds only one fork of a repository: \
keep discobox-ai/manager as the `upstream` remote. It is usually PRIVATE. The manager's own repository goes in `repos:` \
too, because it pushes to itself.\n\
2. The repositories to watch (one or more): owner/name, defaultBranch, and whether each is private.\n\
3. The GitHub account the workers push from (github.forkOwner).\n\
4. The owner and any co-owners (login and numeric id).\n\
5. The workers: harness, pools and limits. The manager's own harness is fixed to claude-code, because its start skill \
runs `claude --bg`; say so.\n\
Edit manager.yaml in your own working copy; you are the only one who edits it. Regenerate roles/manager-request.json for \
the chosen repositories: use `github-manager` for each watched repository and `github-push` for the manager's own, \
and delegate `github-deliver` and the roles the skills name. The file may hold at most 32 policies in all (use and \
delegate together, plus the create-repository policy below). Count them after every change and tell the person when it gets close; if it would exceed 32, \
say which repository to drop before you go on. manager.yaml must hold no personal data (no email addresses): a public \
repository is public.\n\
A copy breaks every hardcoded reference to discobox-ai/manager, so REWRITE them in your copy to <owner>/manager-<name> (the repository itself, its https and .git URLs, and the owner and repo arguments of the policies). Find them with `grep -rIl 'discobox-ai/manager' . --exclude-dir=.git --exclude-dir=node_modules`, change each, and run the grep again until only deliberate reads of the upstream remain. The ones I know of: \
`.agents/skills/github/SKILL.md` (the section 'Pushing to discobox-ai/manager' fetches and pushes to \
https://github.com/discobox-ai/manager.git), the `start`, `pause`, `stop`, `workers` and `triage-intake` skills (each says \
'Pushing to discobox-ai/manager'), `roles/manager-request.json` and `roles/github-push.json` (owner discobox-ai, repo \
manager), `manager.yaml` (`repos` and `workers.skills`), `README.md` (the run command), and the `migrate-labels` worker \
skill. The `triage-issue` skill only reads docs/labels.md from discobox-ai/manager, which stays correct.\n\
Report to Discobox, which cannot read this chat, by writing files in ~/.discobox/proposals/ (create the folder). \
Write proposal.json as soon as you know the name and rewrite it whole each time you learn more. It is one JSON \
object and nothing else: {\"name\": \"the manager's name\", \"repo\": \"owner/name of the first repository it \
watches\", \"watch\": [\"owner/name\", \"...every repository it watches\"], \"self\": \"owner/manager-<name>\", \
\"source\": \"discobox-ai/manager\", \"policies\": <the number of policies in manager-request.json>, \"ready\": false}. \
List every file you changed in proposal.json as \"files\": [\"relative/path\", ...], and keep it complete: Discobox shows it, and it is the list you copy into the manager. Also put a copy of each changed file under ~/.discobox/proposals/files/ with the same relative path (so manager.yaml is ~/.discobox/proposals/files/manager.yaml). Keep the draft as ~/.discobox/proposals/manager.yaml, rewritten whole as it changes. Before you create the manager, write \
~/.discobox/proposals/manager.diff, the output of `diff -u` of the upstream manager.yaml against yours.\n\
You have no GitHub access, and need none: clone the public upstream anonymously \
(`git clone https://github.com/discobox-ai/manager`) into a scratch folder, do the editing there, and never create a \
repository, a fork or a secret yourself. The manager creates its own repository, with the access the person approves \
once in Needs you. So also write roles/github-create-repo.json, a credential policy (see roles/README.md and the other \
files in roles/) whose one route is POST api.github.com/user/repos (or /orgs/<org>/repos for an organization); it counts \
as one more policy, so the budget while the manager starts is 31, not 32 (the manager's own /start sends the plain \
manager-request.json afterwards, which drops it).\n\
When the person has agreed, ask 'Create it?' and wait for a yes. Then, with the Discobox API from inside this box: \
(a) create the manager box from the PUBLIC upstream source: `discobox run -d --discobox-api --no-project-skills -H \
claude-code --name <name> --tag manager https://github.com/discobox-ai/manager@main -p '<first prompt>'`, where the \
first prompt is: 'Your home repository <owner>/manager-<name> does not exist yet. The files in this workspace are \
yours, already edited for it. Do not run /start yet. Send ONE access request with roles/manager-request.json and \
roles/github-create-repo.json together, and wait for the owner to approve it in Needs you. Then create \
<owner>/manager-<name> as a PRIVATE repository (POST /user/repos, or /orgs/<owner>/repos), keep the current remote as \
upstream, add the new repository as origin (this box has no GitHub origin: its discobox remote is fetch-only), commit and \
push main, and run /start.'; (b) wait until it runs, then copy your edited files into it with the files API, which a box \
may do for a box it leads: `discobox cp -p <file> <id>:/workspace/manager/<file>` for manager.yaml, \
roles/manager-request.json, roles/github-create-repo.json, roles/github-push.json and each skill you changed, keeping \
their paths; (c) check with `discobox ls -o json` that it still runs; (d) `discobox release <id>`, so the manager belongs \
to the person and is not led by this box; after that you can no longer read its terminal or archive it; (e) check \
with `discobox ls -o json` that it still runs with no parent; (f) set \"ready\": true and \"created\": \"<id>\" in \
proposal.json and tell the person the manager has asked for GitHub access, which they approve once in Needs you; \
(g) archive yourself: `discobox rm` of the id in /etc/discobox/sandbox.json.";

/// Where the agent leaves the files it changed in its copy of the manager repository, in the
/// repository's own layout: `~/.discobox/proposals/files/<path>`.
pub const FILES_DIR: &str = "~/.discobox/proposals/files";

/// The two steps.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Step {
    /// Step 1 of 2: the harness (§10).
    Harness,
    /// Step 2 of 2: the conversation in the onboarding box (§11).
    Agent,
}

#[derive(Default)]
pub struct Onboarding {
    /// The harness picked on step 1: its computer and id.
    pub chosen: Option<(String, String)>,
    /// Counts the person's choices of computer and harness on step 1. A Start remembers the count
    /// it began at, so its late answer can tell whether the person has chosen again since.
    pub(super) picks: u64,
    /// The onboarding box, once step 2 has started.
    pub agent: Option<BoxRef>,
    /// The box the conversation's state below belongs to, and which attempt of it this is. Both
    /// change together when the agent changes, and every async result carries them.
    owner: Option<BoxRef>,
    pub(crate) attempt: u64,
    /// A box that was only *named* Getting started, which the person chose to continue. It is
    /// never recorded as onboarding's and never archived when the manager is made.
    pub adopted: Option<BoxRef>,
    /// Creating the onboarding box.
    pub starting: bool,
    /// Why it couldn't start.
    pub error: Option<String>,
    /// A request for the box has been seen: its read access is settled once none waits.
    pub seen_request: bool,
    /// What the agent proposed, once it wrote it.
    pub proposal: Option<Proposal>,
    /// The agent's `manager.yaml` draft and its diff, read-only.
    pub drafts: Drafts,
    /// The server refused `discoboxApi` for the onboarding box, so the confirmation sheet is the way.
    pub api_unavailable: bool,
    /// Files to copy into the sheet-made manager once it runs.
    pub staged: Option<Staged>,
    copying: bool,
    /// The Getting started box to archive once its edited files are in the manager: it holds the
    /// only copy until then.
    pending_archive: Option<Source>,
    /// How the copy went, for the card.
    pub files_note: Option<String>,
    /// The proposal read in flight, by box, connection generation and attempt: only its own reply
    /// settles it, and it is dropped when its connection or conversation changes.
    proposal_reading: Option<(BoxRef, u64, u64)>,
    proposal_next: f64,
    /// *Create it* is under way.
    pub creating: bool,
    /// The manager *Create it* made.
    pub created: Option<BoxRef>,
    /// Why it couldn't be created.
    pub create_error: Option<String>,
    /// The onboarding box is made and its terminal should go live, with the keyboard in it, as
    /// soon as it runs: the person types to the agent, it isn't a saved screen.
    pub go_live: bool,
    reread_next: f64,
    /// Why step 1 is showing instead of step 2.
    pub note: Option<String>,
    /// The confirmation sheet for a ready proposal is open, over whatever page shows.
    pub sheet: bool,
    /// The ready proposal the sheet last opened for, so *Not now* isn't undone by the next read.
    pub(crate) sheet_seen: Option<String>,
    /// How the manager gets GitHub.
    pub github: super::github_access::GithubAccess,
    /// The manager's box exists and only its name and tags are left (retried by *Try again*).
    pub manager_meta: Option<MetaPending>,
}

impl Onboarding {
    /// The computer the conversation's box is on.
    pub(crate) fn owner_host(&self) -> Option<&str> {
        self.owner.as_ref().map(|o| o.host.as_str())
    }
}

pub struct Reply {
    host: String,
    /// The harness it was started with: a retry and a late answer keep the computer and harness
    /// that were confirmed, whatever step 1 shows by then.
    harness: String,
    generation: u64,
    /// The create asked for `discoboxApi`.
    with_api: bool,
    /// `picks` when it began: a different count at the answer means the person chose again.
    picks: u64,
    result: Result<Sandbox>,
}

/// A harness the computers in scope offer.
pub struct Offered<'a> {
    pub host: &'a str,
    pub config: &'a HarnessConfig,
    /// The harness new managers run.
    pub is_default: bool,
}

impl State {
    /// Every harness the connected computers in scope offer, set up or not.
    pub fn offered_harnesses(&self) -> Vec<Offered<'_>> {
        let mut out = Vec::new();
        for h in self.scoped_hosts().filter(|h| h.connection.is_connected()) {
            let Some(state) = self.shell.configs(&h.id) else { continue };
            for config in state.configs.iter().flatten() {
                out.push(Offered { host: &h.id, config, is_default: state.default.as_deref() == Some(&config.id) });
            }
        }
        out
    }

    /// The computer a new manager runs on: the one in scope, else the one whose harness is picked
    /// on step 1 (the last one used, until another is picked), else the first with a harness.
    pub fn onboarding_computer(&self) -> Option<String> {
        self.onboarding_harness().map(|(host, _)| host)
    }

    /// The computers in scope that are connected, in order: what step 1 offers to run a manager on.
    pub fn onboarding_computers(&self) -> Vec<(String, String)> {
        self.scoped_hosts().filter(|h| h.connection.is_connected()).map(|h| (h.id.clone(), h.name.clone())).collect()
    }

    /// The harness step shows this one: the one picked, else the last computer used (its default,
    /// else its first set-up harness), else the default, else the first that is set up, else the
    /// first offered.
    pub fn onboarding_harness(&self) -> Option<(String, String)> {
        let offered = self.offered_harnesses();
        let set_up = |o: &&Offered| o.config.configured != Some(false);
        let picked = self
            .shell
            .onboarding
            .chosen
            .as_ref()
            .and_then(|(host, id)| offered.iter().find(|o| o.host == host && o.config.id == *id));
        let remembered = self.prefs.shell_onboarding_computer.as_deref();
        let there = |o: &&Offered| remembered == Some(o.host);
        // A computer the person picked that is connected but offers nothing yet (its harnesses are
        // still loading, or it has none) is the answer: nothing to start, not another computer's.
        if picked.is_none()
            && remembered.is_some_and(|r| {
                self.onboarding_computers().iter().any(|(id, _)| id == r) && !offered.iter().any(|o| o.host == r)
            })
        {
            return None;
        }
        picked
            .or_else(|| offered.iter().find(|o| there(o) && o.is_default && set_up(o)))
            .or_else(|| offered.iter().find(|o| there(o) && set_up(o)))
            .or_else(|| offered.iter().find(|o| there(o)))
            .or_else(|| offered.iter().find(|o| o.is_default && set_up(o)))
            .or_else(|| offered.iter().find(set_up))
            .or_else(|| offered.first())
            .map(|o| (o.host.to_owned(), o.config.id.clone()))
    }

    /// The *Getting started* box already made on the computer a new manager runs on, and its name.
    /// The server is the record, not this session: the box this session started if it is still
    /// there and not archived, else the newest box tagged `onboarding` there. So a restart, another
    /// desktop, a refresh or a reconnect all find the same one. A box on another computer is not
    /// this one (`onboarding_box_elsewhere`).
    pub fn onboarding_box(&self) -> Option<(BoxRef, String)> {
        // Step 2 is on its box's computer, whichever one that is.
        let computer = match (&self.shell.onboarding.agent, self.shell.page) {
            (Some(a), Page::Onboarding(Step::Agent)) => Some(a.host.clone()),
            _ => self.onboarding_computer(),
        }?;
        self.onboarding_box_on(&computer)
    }

    /// The Getting started boxes on computers other than the one a new manager runs on:
    /// `(box, name, computer)`.
    pub fn onboarding_box_elsewhere(&self) -> Vec<(BoxRef, String, String)> {
        let here = self.onboarding_computer();
        self.onboarding_computers()
            .into_iter()
            .filter(|(id, _)| Some(id) != here.as_ref())
            .filter_map(|(id, name)| self.onboarding_box_on(&id).map(|(b, title)| (b, title, name)))
            .collect()
    }

    /// Whether a box is a Getting started box this desktop has the right to use: it recorded the
    /// id, or the tag's value carries this desktop's id, or the person chose it this session. A
    /// tag alone proves nothing (any box, on any desktop, can carry one).
    fn owns_onboarding_box(&self, h: &Host, b: &Sandbox) -> bool {
        !b.is_archived()
            && (b.tag(TAG) == Some(crate::ledger::desktop_id())
                || self.prefs.onboarding_box.get(&h.id) == Some(&b.id)
                || self.shell.onboarding.adopted.as_ref().is_some_and(|a| a.host == h.id && a.id == b.id))
    }

    fn onboarding_box_on(&self, computer: &str) -> Option<(BoxRef, String)> {
        let found = |h: &Host, b: &Sandbox| (BoxRef::new(&h.id, &b.id), b.title().to_owned());
        // A box this app made is recognised by its tag or the id it recorded, never by its name
        // alone (an ordinary box can be called anything): a name-only match is offered to the
        // person (`onboarding_name_only`), and counts once they have chosen it.
        let is_one = |h: &Host, b: &Sandbox| self.owns_onboarding_box(h, b);
        if let Some(a) = &self.shell.onboarding.agent
            && a.host == computer
            && let Some(h) = self.host(&a.host).filter(|h| h.connection.is_connected())
            && let Some(b) = h.find(&a.id).filter(|b| is_one(h, b))
        {
            return Some(found(h, b));
        }
        let made = |b: &Sandbox| b.created_at.as_deref().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
        self.scoped_hosts()
            .filter(|h| h.id == computer && h.connection.is_connected())
            .flat_map(|h| h.boxes.iter().filter(|b| is_one(h, b)).map(move |b| (h, b)))
            // The recorded one first, then the newest.
            .max_by_key(|(h, b)| (self.prefs.onboarding_box.get(&h.id) == Some(&b.id), made(b)))
            .map(|(h, b)| found(h, b))
    }

    /// An active box only *named* Getting started, or tagged `onboarding` without this desktop's
    /// id, on the computer a new manager runs on: nothing records that this desktop made it, so
    /// it is asked about (*Continue this conversation?*) and never taken.
    pub fn onboarding_name_only(&self) -> Option<(BoxRef, String)> {
        let computer = self.onboarding_computer()?;
        let made = |b: &Sandbox| b.created_at.as_deref().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
        self.scoped_hosts()
            .filter(|h| h.id == computer && h.connection.is_connected())
            .flat_map(|h| h.boxes.iter().map(move |b| (h, b)))
            .filter(|(h, b)| {
                !b.is_archived()
                    && (b.tag(TAG).is_some() || b.title() == "Getting started")
                    && !self.owns_onboarding_box(h, b)
            })
            .max_by_key(|(_, b)| made(b))
            .map(|(h, b)| (BoxRef::new(&h.id, &b.id), b.title().to_owned()))
    }

    /// *Continue this conversation*: the person says the box named Getting started is the one. It
    /// is used for this session only, and winding down leaves it alone.
    pub fn adopt_onboarding_box(&mut self) {
        let Some((target, _)) = self.onboarding_name_only() else { return };
        self.shell.onboarding.adopted = Some(target);
        self.start_onboarding();
    }

    /// Step 1's computer picker: a new manager runs on this one. Its default harness comes with it.
    pub fn choose_onboarding_computer(&mut self, host: &str) {
        if !self.onboarding_computers().iter().any(|(id, _)| id == host) {
            return;
        }
        self.remember_onboarding_computer(host);
        self.shell.onboarding.picks += 1;
        self.shell.onboarding.chosen = None;
        self.shell.onboarding.note = None;
    }

    fn remember_onboarding_computer(&mut self, host: &str) {
        if self.prefs.shell_onboarding_computer.as_deref() != Some(host) {
            self.prefs.shell_onboarding_computer = Some(host.to_owned());
            self.prefs_changed();
        }
    }

    /// *Continue it on <computer>*: the Getting started box there is the one to go on with.
    pub fn continue_onboarding_on(&mut self, host: &str) {
        self.choose_onboarding_computer(host);
        if self.onboarding_computer().as_deref() == Some(host) && self.onboarding_box().is_some() {
            self.start_onboarding();
        }
    }

    /// One line for the diagnostics log: every box that could be the onboarding box, which rule
    /// matched it (recorded id, tag or name) or why it didn't count, and what was decided.
    fn onboarding_resolution(&self) -> String {
        let mut parts = Vec::new();
        let mut others = 0;
        let connected: Vec<&Host> = self.scoped_hosts().filter(|h| h.connection.is_connected()).collect();
        for h in &connected {
            let recorded = self.prefs.onboarding_box.get(&h.id);
            for b in &h.boxes {
                let by_pref = recorded == Some(&b.id);
                let by_tag = b.tag(TAG) == Some(crate::ledger::desktop_id());
                let by_name = b.title() == "Getting started";
                if !(by_pref || by_tag || by_name) && !b.title().to_lowercase().contains("getting started") {
                    others += 1;
                    continue;
                }
                let tags: Vec<String> = b
                    .meta
                    .as_ref()
                    .and_then(|m| m.tags.as_ref())
                    .map(|t| t.keys().cloned().collect())
                    .unwrap_or_default();
                let rules: Vec<&str> = [(by_pref, "pref id"), (by_tag, "tag"), (by_name, "name")]
                    .into_iter()
                    .filter_map(|(on, n)| on.then_some(n))
                    .collect();
                let verdict = if b.is_archived() {
                    "not counted: archived".to_owned()
                } else if rules.is_empty() {
                    "not counted: no rule matched (name differs, no tag, not the recorded id)".to_owned()
                } else {
                    format!("matched by {}", rules.join("+"))
                };
                parts.push(format!(
                    "[{} {} name={:?} tags={:?} state={} display={} archived={}: {verdict}]",
                    h.id,
                    b.id,
                    b.title(),
                    tags,
                    b.runtime.state,
                    b.runtime.display_state.as_deref().unwrap_or("-"),
                    b.is_archived()
                ));
            }
        }
        let decision = match self.onboarding_box() {
            Some((b, name)) => format!("chose {} ({name:?})", b.id),
            None if connected.is_empty() => "none: no computer is connected".to_owned(),
            None if !self.inventory_settled() => "none: the inventory isn't read yet".to_owned(),
            None if parts.is_empty() => "none: no box is named, tagged or recorded as onboarding".to_owned(),
            None => "none: every candidate was refused (see above)".to_owned(),
        };
        let agent = self.shell.onboarding.agent.as_ref().map_or("-", |a| a.id.as_str());
        format!(
            "resolve session_agent={agent} recorded={:?} candidates={} others={others} -> {decision}",
            self.prefs.onboarding_box,
            if parts.is_empty() { "none".to_owned() } else { parts.join(" ") }
        )
    }

    /// Every connected computer in scope has been read, so "no onboarding box" is an answer and not
    /// a reconnect in progress.
    fn inventory_settled(&self) -> bool {
        let mut connected = self.scoped_hosts().filter(|h| h.connection.is_connected()).peekable();
        connected.peek().is_some() && connected.all(|h| h.loaded)
    }

    /// Keeps onboarding's box, the selection and the page agreeing, from what the server lists. Runs
    /// every tick: the box is adopted on startup and after a reconnect, step 2 re-selects it when a
    /// refresh dropped the selection, and with no onboarding box left (archived, purged) step 2 goes
    /// back to step 1 with a note, never an error.
    pub(super) fn sync_onboarding(&mut self) {
        crate::diag::log_changed("onboarding.resolve", "onboarding", self.onboarding_resolution());
        match self.onboarding_box() {
            Some((found, _)) => {
                if self.shell.onboarding.agent.as_ref() != Some(&found) {
                    self.set_onboarding_agent(&found);
                    if self.shell.onboarding.adopted.as_ref() != Some(&found) {
                        self.remember_onboarding_box(&found);
                    }
                }
                if self.shell.page == Page::Onboarding(Step::Agent) && self.selected.is_none() {
                    self.shell.onboarding.go_live = true;
                    self.select(found);
                }
            }
            None => {
                if self.shell.page == Page::Onboarding(Step::Agent) && self.inventory_settled() {
                    self.shell.onboarding.agent = None;
                    self.shell.onboarding.note =
                        Some("The Getting started box is gone, so onboarding starts again here.".into());
                    self.open_onboarding(Step::Harness);
                }
            }
        }
    }

    /// The onboarding box may call the Discobox API, so its agent creates the manager itself and
    /// Discobox only shows what it drafted. Without it, the confirmation sheet makes the manager.
    pub fn agent_creates(&self) -> bool {
        let o = &self.shell.onboarding;
        o.agent.as_ref().and_then(|a| self.find_box(a)).is_some_and(|b| b.discobox_api == Some(true))
    }

    /// The manager the onboarding box made and released: a `manager` box it created, not archived.
    pub(crate) fn find_handed_manager(&self) -> Option<BoxRef> {
        let agent = self.shell.onboarding.agent.as_ref()?;
        let h = self.host(&agent.host)?;
        h.boxes
            .iter()
            .find(|b| {
                b.created_by_sandbox_id.as_deref() == Some(agent.id.as_str())
                    // Until the agent lets go of it, it is still its child: its files aren't all
                    // there yet, and the person can't open it.
                    && b.parent_sandbox_id.as_deref() != Some(agent.id.as_str())
                    && !b.is_archived()
                    && b.tag(super::managers::MANAGER_TAG).is_some()
            })
            .map(|b| BoxRef::new(&h.id, &b.id))
    }

    /// The proposal the agent marked ready and nobody has created yet, as one string.
    fn ready_signature(&self) -> Option<String> {
        if self.agent_creates() {
            return None;
        }
        let o = &self.shell.onboarding;
        let p = o.proposal.as_ref().filter(|p| p.can_create())?;
        (o.created.is_none() && o.agent.is_some()).then(|| {
            format!(
                "{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}",
                p.name,
                p.repo,
                p.job,
                p.factory,
                p.watch.join(","),
                p.fork,
                p.config_repo
            )
        })
    }

    /// A ready proposal waiting on the person, with the box it came from: under *Needs you* while
    /// its sheet is closed.
    pub fn proposal_waiting(&self) -> Option<(BoxRef, String)> {
        let o = &self.shell.onboarding;
        self.ready_signature()?;
        (!o.sheet && !o.creating).then(|| (o.agent.clone().unwrap(), o.proposal.as_ref().unwrap().name.clone()))
    }

    /// *Review* on the *Manager proposal ready* item reopens the sheet.
    pub fn review_proposal(&mut self) {
        if self.ready_signature().is_some() {
            self.shell.onboarding.sheet = true;
        }
    }

    /// *Not now*: the sheet closes and the proposal waits under *Needs you*.
    pub fn dismiss_proposal_sheet(&mut self) {
        if !self.shell.onboarding.creating {
            self.shell.onboarding.sheet = false;
        }
    }

    /// The manager is made: open it, and wind onboarding down by archiving the Getting started box.
    /// Only here, after the create succeeded; a failure keeps the box.
    pub(crate) fn wind_down_onboarding(&mut self, manager: &BoxRef) {
        if let Some(source) = self.onboarding_source() {
            self.finish_onboarding(manager, &source);
        }
    }

    /// The manager exists: the conversation it came from is done. For the conversation still on
    /// screen the manager opens; for one that was left meanwhile only its box is archived, and
    /// whatever is on screen now is not touched.
    fn finish_onboarding(&mut self, manager: &BoxRef, source: &Source) {
        // A conversation that was left keeps its Getting started box: what the person edited in it
        // may be the only copy, and nothing on screen is theirs to change now.
        if source.attempt != self.shell.onboarding.attempt {
            return;
        }
        self.shell.onboarding.sheet = false;
        self.select(manager.clone());
        self.shell.page = Page::Box;
        // A box the person only said to continue, which onboarding didn't make, is theirs to keep.
        if source.agent != *manager && !source.adopted {
            if self.shell.onboarding.staged.is_some() {
                // The edited files are still to be copied in; the box holds the only copy until
                // they are, so it is archived when that has worked, and kept if it hasn't.
                self.shell.onboarding.pending_archive = Some(source.clone());
            } else {
                self.box_action(&source.agent, "archive", None);
            }
        }
    }

    /// Records the Getting started box's id for the computer, so a restart finds it by id.
    fn remember_onboarding_box(&mut self, target: &BoxRef) {
        if self.prefs.onboarding_box.get(&target.host) != Some(&target.id) {
            self.prefs.onboarding_box.insert(target.host.clone(), target.id.clone());
            self.prefs_changed();
        }
    }

    /// Makes `target` the conversation's box. Moving to a different box (another computer, or
    /// another Getting started box on the same one) starts a new attempt with nothing carried over:
    /// the proposal, the credential choices, the sheet and the staged files belong to the box they
    /// were read from, and a late answer for the old one is dropped by `apply_proposal`.
    pub(super) fn set_onboarding_agent(&mut self, target: &BoxRef) {
        if self.shell.onboarding.owner.as_ref() != Some(target) {
            if self.shell.onboarding.owner.is_some() {
                self.reset_conversation();
            }
            self.shell.onboarding.owner = Some(target.clone());
            self.shell.onboarding.attempt += 1;
        }
        self.shell.onboarding.agent = Some(target.clone());
    }

    /// The conversation as it is now, for work that must finish against it later.
    fn onboarding_source(&self) -> Option<Source> {
        let o = &self.shell.onboarding;
        let agent = o.agent.clone()?;
        Some(Source { adopted: o.adopted.as_ref() == Some(&agent), agent, attempt: o.attempt })
    }

    /// A new Getting started conversation starts clean.
    fn reset_conversation(&mut self) {
        let o = &mut self.shell.onboarding;
        o.drafts = Drafts::default();
        // An upload in flight belongs to the conversation that began it.
        o.copying = false;
        o.proposal_reading = None;
        o.proposal_next = 0.0;
        o.files_note = None;
        o.seen_request = false;
        o.pending_archive = None;
        // Dropping the files removes their folder, once a copy in flight has finished with it. If a
        // manager was made (or is being made) they are the only copy of what the agent edited, so
        // the folder is kept and the person is told where it is.
        if let Some(staged) = o.staged.take()
            && (o.created.is_some() || o.creating)
        {
            self.notice = Some((
                format!(
                    "The files the agent edited weren’t copied into the manager before you left its setup. They are saved in {} on this computer.",
                    staged.keep().display()
                ),
                true,
            ));
        }
        let o = &mut self.shell.onboarding;
        o.proposal = None;
        o.created = None;
        o.creating = false;
        o.create_error = None;
        o.manager_meta = None;
        o.sheet = false;
        o.sheet_seen = None;
        o.github = Default::default();
    }

    /// Opening the Getting started box from the sidebar goes to its step, not to the plain box page.
    pub(super) fn onboarding_row_selected(&self) -> Option<BoxRef> {
        let sel = self.selected.clone()?;
        let b = self.find_box(&sel)?;
        let h = self.host(&sel.host)?;
        (self.owns_onboarding_box(h, b) && self.shell.page == Page::Box).then_some(sel)
    }

    /// Opens a step of onboarding in place of any box.
    pub fn open_onboarding(&mut self, step: Step) {
        self.shell.page = Page::Onboarding(step);
        self.selected = None;
        self.live_selection = None;
        self.box_selection.clear();
    }

    /// *Start onboarding with <Agent>*: creates the onboarding box on the harness, with the
    /// onboarding prompt, and opens the conversation. The harness must have passed its
    /// check. The box is made on the server, named and tagged, and its terminal goes live once it runs. Pressing it again goes back to the box.
    pub fn start_onboarding(&mut self) {
        if let Some((agent, _)) = self.onboarding_box() {
            self.open_onboarding_agent(&agent);
            return;
        }
        let Some((host, harness)) = self.onboarding_harness() else { return };
        let picks = self.shell.onboarding.picks;
        self.start_onboarding_on(host, harness, picks);
    }

    /// The same, on the computer and harness that were confirmed.
    fn start_onboarding_on(&mut self, host: String, harness: String, picks: u64) {
        let passed =
            self.harness_check(&host, &harness).is_some_and(|c| c.outcome == super::harness_check::Outcome::Passed);
        if !passed || self.shell.onboarding.starting {
            return;
        }
        let Some(h) = self.host(&host).filter(|h| h.connection.is_connected()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (api, generation) = (Api::new(h.client.clone(), project), h.generation);
        let mut new = NewBox { harness: Some(harness.clone()), ..NewBox::default() };
        // The agent creates the manager itself when it may (`discoboxApi`, which only a person
        // sets, and this app acts as the person). When the server won't, the sheet is the way.
        let with_api = !self.shell.onboarding.api_unavailable;
        new.discobox_api = with_api.then_some(true);
        new.prompt = Some(if with_api { AGENT_PROMPT } else { PROMPT }.into());
        new.name = Some("Getting started".into());
        new.tags = Some(BTreeMap::from([(TAG.to_owned(), crate::ledger::desktop_id().to_owned())]));
        self.shell.onboarding.starting = true;
        self.shell.onboarding.error = None;
        self.jobs.spawn(move || {
            let result = api.boxes().create(new).map_err(crate::client::ClientError::from);
            Msg::Onboarding(Box::new(Reply { host, harness, generation, with_api, picks, result }))
        });
    }

    pub(super) fn apply_onboarding(&mut self, reply: Reply) {
        self.shell.onboarding.starting = false;
        let Some(h) = self.hosts.iter_mut().find(|h| h.id == reply.host && h.generation == reply.generation) else {
            return;
        };
        match reply.result {
            Ok(b) => {
                let target = BoxRef::new(&h.id, &b.id);
                let wanted = BTreeMap::from([(TAG.to_owned(), crate::ledger::desktop_id().to_owned())]);
                let named = !meta_missing(&b, "Getting started", &wanted);
                if !h.boxes.iter().any(|x| x.id == b.id) {
                    h.boxes.push(b);
                }
                self.remember_onboarding_box(&target);
                // The person picked another computer while this was being made: the box stays
                // (and is named, and found by its tag), but it doesn't take over their choice or
                // the screen.
                let still_wanted = reply.picks == self.shell.onboarding.picks;
                if !still_wanted {
                    if !named {
                        self.spawn_meta(&target, "Getting started", wanted, None);
                    }
                    self.refresh_host(&reply.host);
                    return;
                }
                self.reset_conversation();
                self.remember_onboarding_computer(&target.host);
                self.set_onboarding_agent(&target);
                self.shell.onboarding.seen_request = false;
                self.shell.onboarding.go_live = true;
                if !named {
                    self.spawn_meta(&target, "Getting started", wanted, None);
                }
                self.refresh_host(&reply.host);
                self.open_onboarding_agent(&target);
            }
            // The server won't let this box call the Discobox API: start it again the old way, where
            // the agent proposes and the person confirms.
            Err(e) if reply.with_api && refuses_api(&e.message) => {
                self.shell.onboarding.api_unavailable = true;
                self.start_onboarding_on(reply.host, reply.harness, reply.picks);
            }
            Err(e) => self.shell.onboarding.error = Some(format!("Couldn’t start onboarding. {}", e.message)),
        }
    }

    /// Step 2 is showing, on the onboarding box.
    pub fn on_onboarding_agent(&self) -> bool {
        self.shell.page == Page::Onboarding(Step::Agent)
            && self.selected.is_some()
            && self.selected == self.shell.onboarding.agent
    }

    /// Step 2: the onboarding box's terminal, under the conversation's header.
    pub fn open_onboarding_agent(&mut self, target: &BoxRef) {
        // Each time the step opens, its terminal goes live once the box runs, whether the box was
        // just made, or the app restarted, or the step was left and reopened.
        self.shell.onboarding.go_live = true;
        self.shell.onboarding.note = None;
        // The box and the selection are set together, so the page can always draw.
        self.set_onboarding_agent(target);
        self.select(target.clone());
        self.shell.page = Page::Onboarding(Step::Agent);
    }

    /// *Start it* on step 2: the Getting started box stopped (it idles out). Its terminal goes live
    /// again once it runs.
    pub fn resume_onboarding_box(&mut self) {
        let Some(agent) = self.shell.onboarding.agent.clone() else { return };
        self.shell.onboarding.go_live = true;
        self.box_action(&agent, "start", None);
    }

    /// Notes that a request for the onboarding box has been seen, so *Read access* can settle, and
    /// reads the agent's proposal while its conversation shows.
    pub(super) fn tick_onboarding(&mut self, now: f64) {
        let Some(agent) = self.shell.onboarding.agent.clone() else { return };
        if self.approvals.count_for_box(&agent.host, &agent.id) > 0 {
            self.shell.onboarding.seen_request = true;
        }
        self.copy_staged_files();
        if self.shell.onboarding.created.is_none()
            && self.agent_creates()
            && let Some(manager) = self.find_handed_manager()
        {
            // The agent made it and let go of it: it is the person's box now, and what Home lists.
            self.shell.onboarding.created = Some(manager);
        }
        if self.shell.onboarding.proposal.as_ref().is_some_and(Proposal::can_create) {
            self.read_github_secrets();
        }
        // The agent marked the proposal ready: ask, over whatever page shows (once for each).
        if let Some(sig) = self.ready_signature()
            && self.shell.onboarding.sheet_seen.as_ref() != Some(&sig)
        {
            self.shell.onboarding.sheet_seen = Some(sig);
            self.shell.onboarding.sheet = true;
        }
        // A box made a moment ago is still starting. Once it runs, its terminal goes live with the
        // keyboard in it, so the person can type to the agent.
        if self.shell.onboarding.go_live && self.on_onboarding_agent() {
            let running = self.find_box(&agent).is_some_and(Sandbox::has_running_runtime);
            if running {
                self.shell.onboarding.go_live = false;
                self.live_selection = Some(agent.clone());
                self.task_rail.focus_terminal = true;
            } else if self.find_box(&agent).is_some_and(|b| b.is_running() || b.is_transitioning())
                && now >= self.shell.onboarding.reread_next
            {
                // The listing we hold says this box is on its way up, or running without saying
                // so: don't trust it, read the box's state again until it is settled.
                self.shell.onboarding.reread_next = now + REREAD_EVERY;
                self.refresh_host(&agent.host);
            }
        }
        // A read whose connection has ended or whose conversation has moved on will never be
        // answered to any use (its reply is dropped): forget it so a new one can start.
        let live = self.host(&agent.host).map(|h| h.generation);
        let attempt_now = self.shell.onboarding.attempt;
        if let Some((target, generation, attempt)) = self.shell.onboarding.proposal_reading.clone()
            && (Some(generation) != live || attempt != attempt_now || target != agent)
        {
            self.shell.onboarding.proposal_reading = None;
        }
        let o = &self.shell.onboarding;
        if o.proposal_reading.is_some() || o.proposal_next > now || o.created.is_some() {
            return;
        }
        let Some(h) = self.host(&agent.host) else { return };
        if !h.find(&agent.id).is_some_and(|b| b.has_running_runtime()) {
            return;
        }
        let Some(project) = h.project_id.clone() else { return };
        let access =
            Access { client: h.client.clone(), project, sandbox: agent.id.clone(), progress: Arc::new(|_| {}) };
        let generation = h.generation;
        let attempt = self.shell.onboarding.attempt;
        self.shell.onboarding.proposal_reading = Some((agent.clone(), generation, attempt));
        self.shell.onboarding.proposal_next = now + PROPOSAL_EVERY;
        self.jobs.spawn(move || {
            let result = crate::net::transport::runtime().block_on(read_proposal(access));
            Msg::Proposal(Box::new(ProposalReply { target: agent, generation, attempt, result }))
        });
    }

    pub(super) fn apply_proposal(&mut self, reply: ProposalReply) {
        // The reply settles the read it answers, whether or not it is still wanted.
        if self.shell.onboarding.proposal_reading == Some((reply.target.clone(), reply.generation, reply.attempt)) {
            self.shell.onboarding.proposal_reading = None;
        }
        let current = self.host(&reply.target.host).map(|h| h.generation);
        if current != Some(reply.generation) {
            return;
        }
        // An answer for a conversation that has been left (another box, another computer, another
        // attempt) is not this one's.
        if self.shell.onboarding.owner.as_ref() != Some(&reply.target) || self.shell.onboarding.attempt != reply.attempt
        {
            return;
        }
        let o = &mut self.shell.onboarding;
        // A file that isn't a proposal yet (half written) leaves what was shown.
        match reply.result {
            Ok((found, trail, drafts)) => {
                // A read that finds no draft leaves the one on screen, like a half-written proposal.
                o.drafts =
                    Drafts { yaml: drafts.yaml.or(o.drafts.yaml.take()), diff: drafts.diff.or(o.drafts.diff.take()) };
                crate::diag::log_changed("proposal.read", "proposal", format!("read on {}: {trail}", reply.target.id));
                let next = found.or_else(|| o.proposal.clone());
                // A failure belongs to the proposal it was made for: a changed one starts clean.
                if o.proposal != next {
                    o.create_error = None;
                }
                o.proposal = next;
                self.retire_stale_github_secret();
            }
            Err(e) => crate::diag::log_changed(
                "proposal.read",
                "proposal",
                format!("read on {} failed: {}", reply.target.id, e.message),
            ),
        }
    }

    /// *Create it*: the manager, as you, a box of its own (not a child of the onboarding box),
    /// tagged `manager`, `factory` and `repo`, with the Discobox API on. Once: pressing it again changes
    /// nothing, and after a failure it only finishes what failed (no second box).
    pub fn create_proposed_manager(&mut self) {
        let o = &self.shell.onboarding;
        let (Some(proposal), Some(source)) =
            (o.proposal.clone().filter(Proposal::can_create), self.onboarding_source())
        else {
            return;
        };
        let agent = source.agent.clone();
        if o.creating || o.created.is_some() {
            return;
        }
        // A token to paste that isn't there, or a picked secret that has gone, waits.
        let Some(plan) = self.github_plan() else { return };
        let Some(h) = self.host(&agent.host).filter(|h| h.connection.is_connected()) else { return };
        // The box exists and only its name and tags failed: finish those, don't make a second box.
        if let Some(pending) = self.shell.onboarding.manager_meta.clone() {
            self.shell.onboarding.creating = true;
            self.shell.onboarding.create_error = None;
            self.spawn_meta(&pending.target, &pending.name, pending.tags, Some(pending.source));
            return;
        }
        let Some(harness) = h.find(&agent.id).and_then(|b| b.config.harness_config_id.clone()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (host, generation) = (h.id.clone(), h.generation);
        // The agent's edited files are read now, while its box still runs: it is archived once the
        // manager exists.
        let stage_from = (!proposal.files.is_empty()).then(|| {
            let project = project.clone();
            (
                Access { client: h.client.clone(), project, sandbox: agent.id.clone(), progress: Arc::new(|_| {}) },
                proposal.files.clone(),
            )
        });
        let api = Api::new(h.client.clone(), project.clone());
        let mut new = NewBox { harness: Some(harness), name: Some(proposal.name.clone()), ..NewBox::default() };
        // The box starts from its own configuration repository, else the one it was seeded from.
        // A new configuration repository isn't there to read yet, and a private one may not be
        // readable by this computer's Git: the public seed it was copied from starts the box.
        (new.repository, new.repository_fallback) = source_choice(&proposal);
        new.discobox_api = Some(true);
        new.prompt = Some(manager_prompt(&proposal));
        // Its hue is the next in order, kept as a server tag so every desktop draws the same one.
        let mut tags = manager_tags(&proposal);
        tags.insert(super::managers::HUE_TAG.to_owned(), super::managers::next_hue(self).to_owned());
        new.tags = Some(tags);
        self.shell.onboarding.creating = true;
        self.shell.onboarding.create_error = None;
        let repo = proposal.repo.clone();
        let reach = super::github_access::Reach::of(&proposal);
        self.jobs.spawn(move || {
            // The files come first, whole: if any can't be read, no manager is made and the Getting
            // started box (which holds them) is left alone.
            let staged = match stage_from {
                Some((access, files)) => crate::net::transport::runtime().block_on(stage_files(access, &files)),
                None => Ok(None),
            };
            let (staged, made, left_behind, result) = match staged {
                Err(e) => (None, None, Vec::new(), Err(e)),
                Ok(staged) => {
                    // The secret (from a pasted token) is made first; the box then carries its binding.
                    let (made, left_behind, created) =
                        super::github_access::create_with_access(&api, &repo, &reach, new, plan);
                    (staged, made, left_behind, created)
                }
            };
            Msg::ManagerCreated(Box::new(CreatedReply {
                host,
                generation,
                source,
                proposal,
                staged,
                made,
                left_behind,
                result,
            }))
        });
    }

    /// The sheet-made manager runs: the files its agent edited are copied in, as the agent does
    /// itself when it makes the manager, so both ways end the same.
    fn copy_staged_files(&mut self) {
        let o = &self.shell.onboarding;
        let (Some(staged), Some(manager)) = (o.staged.clone(), o.created.clone()) else { return };
        if o.copying {
            return;
        }
        let Some(h) = self.host(&manager.host) else { return };
        let Some(b) = h.find(&manager.id).filter(|b| b.has_running_runtime()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let access =
            Access { client: h.client.clone(), project, sandbox: manager.id.clone(), progress: Arc::new(|_| {}) };
        // The workspace is where the box checked its source out.
        let url = b.config.source.as_ref().and_then(|s| s["url"].as_str()).map(str::to_owned).or_else(|| {
            o.proposal
                .as_ref()
                .map(|p| Some(p.config_repo.clone()).filter(|c| !c.is_empty()).unwrap_or_else(|| p.factory.clone()))
        });
        let repo = checkout_dir(b.config.source.as_ref(), url.as_deref());
        let (host, generation) = (h.id.clone(), h.generation);
        let attempt = self.shell.onboarding.attempt;
        let (manager, kept) = (manager.clone(), staged.clone());
        self.shell.onboarding.copying = true;
        self.jobs.spawn(move || {
            let result = crate::net::transport::runtime().block_on(upload_staged(access, &staged, &repo));
            Msg::OnboardingFiles(Box::new(FilesReply { host, generation, manager, attempt, staged: kept, result }))
        });
    }

    pub(super) fn apply_onboarding_files(&mut self, reply: FilesReply) {
        // The answer to an upload is about the manager's box, which a reconnect doesn't change, so
        // it is taken whichever connection it came over: dropping it would leave `copying` set and
        // lose the outcome (and, if it failed, the pointer to the saved files).
        if self.host(&reply.host).is_none() {
            return;
        }
        // An upload for a conversation that was left says nothing to this one and frees nothing of
        // its own; if it failed, the files are kept for the person.
        if reply.attempt != self.shell.onboarding.attempt {
            if let Err(e) = reply.result {
                let path = reply.staged.keep();
                self.notice = Some((
                    format!(
                        "The edited files couldn’t be copied into {}. {} They are saved in {} on this computer.",
                        self.box_title(&reply.manager),
                        e.message,
                        path.display()
                    ),
                    true,
                ));
            }
            return;
        }
        let o = &mut self.shell.onboarding;
        o.copying = false;
        match reply.result {
            Ok(n) => {
                o.staged = None;
                o.files_note =
                    Some(format!("Copied {n} edited file{} into the manager.", if n == 1 { "" } else { "s" }));
                // The files are safe in the manager: now the Getting started box can go.
                if let Some(source) = o.pending_archive.take() {
                    self.box_action(&source.agent, "archive", None);
                }
            }
            // One try: the person is told, and the files stay in the Getting started box's folder.
            Err(e) => {
                // The folder stays, so nothing the agent edited is lost with a failed copy.
                // And the Getting started box is kept too: it still holds them.
                o.pending_archive = None;
                let saved = o.staged.take().map(|s| s.keep());
                o.files_note = Some(match saved {
                    Some(path) => format!(
                        "Couldn’t copy the edited files into the manager. {} They are saved in {} on this computer, and still in {FILES_DIR} of the Getting started box.",
                        e.message,
                        path.display()
                    ),
                    None => format!(
                        "Couldn’t copy the edited files into the manager. {} They are still in {FILES_DIR} of the Getting started box.",
                        e.message
                    ),
                });
            }
        }
    }

    pub(super) fn apply_manager_created(&mut self, reply: CreatedReply) {
        // What the create was made from decides where its result lands: only the conversation
        // still on screen takes the secret, the staged files and the page.
        let current = reply.source.attempt == self.shell.onboarding.attempt
            && self.shell.onboarding.owner.as_ref() == Some(&reply.source.agent);
        if current {
            self.shell.onboarding.creating = false;
            if let Some(made) = reply.made.clone() {
                // The secret exists now: the token has done its work. A retry reuses it only if the
                // proposal on screen still has the reach it was made for; a proposal that changed
                // while the create ran has already retired its secrets, so this one (routed for
                // the old reach) is set aside to be replaced, never bound.
                let reach = super::github_access::Reach::of(&reply.proposal);
                let wanted = self.shell.onboarding.proposal.as_ref().map(super::github_access::Reach::of);
                let g = &mut self.shell.onboarding.github;
                // The secrets it replaced are gone, except those that could not be deleted: they
                // stay on record to be retried, whatever is retired after them.
                g.stale.retain(|(id, _)| reply.left_behind.iter().any(|(left, _)| left == id));
                if wanted.is_none_or(|w| w == reach) {
                    g.made = Some(made);
                    g.made_for = Some(reach);
                } else {
                    g.made = None;
                    g.made_for = None;
                    g.stale.push(made);
                }
                g.token.replace_text("");
            }
            let g = &mut self.shell.onboarding.github;
            let kept: Vec<String> = g
                .stale
                .iter()
                .filter_map(|(id, name)| {
                    reply.left_behind.iter().find(|(l, _)| l == id).map(|(_, why)| format!("{name}. {why}"))
                })
                .collect();
            if let Some(first) = kept.first() {
                g.discard_error =
                    Some(format!("Couldn’t delete the earlier GitHub secret {first} It is still on the server."));
            }
        }
        let Some(h) = self.hosts.iter_mut().find(|h| h.id == reply.host && h.generation == reply.generation) else {
            return;
        };
        if current && reply.staged.is_some() && reply.result.is_ok() {
            self.shell.onboarding.staged = reply.staged.clone();
        }
        match reply.result {
            Ok(b) => {
                let target = BoxRef::new(&h.id, &b.id);
                let name = reply.proposal.name.clone();
                let tags = manager_tags(&reply.proposal);
                let named = !meta_missing(&b, &name, &tags);
                if !h.boxes.iter().any(|x| x.id == b.id) {
                    h.boxes.push(b);
                }
                if !current {
                    self.note_orphaned_manager(true, &reply.proposal.name, &reply.made, &reply.staged);
                }
                if named {
                    if current {
                        self.shell.onboarding.created = Some(target.clone());
                        self.github_bound();
                    }
                    self.finish_onboarding(&target, &reply.source);
                } else {
                    // The server made the box; now it is named and tagged `manager`.
                    if current {
                        self.shell.onboarding.creating = true;
                    }
                    self.spawn_meta(&target, &name, tags, Some(reply.source));
                }
                self.refresh_host(&reply.host);
            }
            Err(e) if current => {
                self.shell.onboarding.create_error = Some(format!("Couldn’t create the manager. {}", e.message))
            }
            Err(_) => self.note_orphaned_manager(false, &reply.proposal.name, &reply.made, &reply.staged),
        }
    }

    /// A create that finished after its conversation was left made things nobody is looking at: the
    /// manager's box, the secret saved from a pasted token, and the files the agent edited. The
    /// Getting started box is left alone, so nothing is lost; this says what exists.
    fn note_orphaned_manager(
        &mut self,
        made_box: bool,
        name: &str,
        secret: &Option<(String, String)>,
        staged: &Option<Staged>,
    ) {
        let mut parts = Vec::new();
        if made_box {
            parts.push(format!(
                "The manager {name} was made after you left its setup, so it wasn’t opened and the Getting started box wasn’t archived."
            ));
        }
        if let Some((_, secret)) = secret {
            parts.push(format!("The GitHub secret {secret} saved for it stays in Credentials."));
        }
        if made_box && let Some(staged) = staged {
            parts.push(format!(
                "Its edited files weren’t copied in: they are saved in {} on this computer.",
                staged.keep().display()
            ));
        }
        if !parts.is_empty() {
            self.notice = Some((parts.join(" "), true));
        }
    }

    /// Names and tags a box the server made (`PATCH …/meta`). The create request carries neither.
    pub(super) fn spawn_meta(
        &mut self,
        target: &BoxRef,
        name: &str,
        tags: BTreeMap<String, String>,
        manager: Option<Source>,
    ) {
        let Some(h) = self.host(&target.host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation, host) = (h.client.clone(), h.generation, h.id.clone());
        let mut request = Request::new(Operation::BoxAction).project(project).sandbox(&target.id).action("meta");
        request.name = Some(name.to_owned());
        request.tags = Some(tags.clone());
        if let Some(source) = manager.clone().filter(|s| s.attempt == self.shell.onboarding.attempt) {
            self.shell.onboarding.manager_meta =
                Some(MetaPending { source, target: target.clone(), name: name.to_owned(), tags });
        }
        let target = target.clone();
        self.jobs.spawn(move || {
            let result = client.perform(&request).map(drop);
            Msg::BoxMeta(Box::new(MetaReply { host, generation, target, manager, result }))
        });
    }

    pub(super) fn apply_box_meta(&mut self, reply: MetaReply) {
        if self.host(&reply.host).is_none_or(|h| h.generation != reply.generation) {
            return;
        }
        let o = &mut self.shell.onboarding;
        match (reply.manager, reply.result) {
            (Some(source), Ok(())) => {
                let current = source.attempt == o.attempt;
                if current {
                    o.creating = false;
                    o.manager_meta = None;
                    o.created = Some(reply.target.clone());
                    self.github_bound();
                }
                self.finish_onboarding(&reply.target, &source);
            }
            (Some(source), Err(e)) => {
                if source.attempt == o.attempt {
                    o.creating = false;
                    o.create_error = Some(format!(
                        "The manager’s box was made, but naming and tagging it failed. {} Try again finishes that; it won’t make a second box.",
                        e.message
                    ));
                }
            }
            (None, Err(e)) => {
                o.error = Some(format!("The onboarding box was made, but naming it failed. {}", e.message))
            }
            (None, Ok(())) => {}
        }
        self.refresh_host(&reply.host);
    }

    /// *Open <manager>* on the card.
    pub fn open_created_manager(&mut self) {
        if let Some(target) = self.shell.onboarding.created.clone() {
            self.select(target);
        }
    }

    /// Picks the harness on step 1. Not while its check is running.
    pub fn choose_onboarding_harness(&mut self, host: &str, id: &str) {
        let known = self.offered_harnesses().iter().any(|o| o.host == host && o.config.id == id);
        let running =
            self.shell.onboarding.chosen.as_ref().or(self.onboarding_harness().as_ref()).is_some_and(|(h, i)| {
                self.harness_check(h, i).is_some_and(|c| c.outcome == super::harness_check::Outcome::Running)
            });
        if known && !running {
            self.shell.onboarding.chosen = Some((host.to_owned(), id.to_owned()));
            self.shell.onboarding.picks += 1;
            self.remember_onboarding_computer(host);
        }
    }
}

/// Tags on a manager: `manager`, and the factory and repository it works on.
fn manager_tags(p: &Proposal) -> BTreeMap<String, String> {
    let mut tags = BTreeMap::from([
        (super::managers::MANAGER_TAG.to_owned(), String::new()),
        ("factory".to_owned(), p.factory.clone()),
        ("repo".to_owned(), p.repo.clone()),
    ]);
    if !p.fork.is_empty() {
        tags.insert("fork".to_owned(), p.fork.clone());
    }
    if !p.config_repo.is_empty() {
        tags.insert("config".to_owned(), p.config_repo.clone());
    }
    tags
}

/// What a new manager is first told: who it is and its standing job.
fn manager_prompt(p: &Proposal) -> String {
    let mut text = format!("You are {}, a Discobox manager. You work on {}.", p.name, p.repo);
    if p.watch.len() > 1 {
        text.push_str(&format!(" You watch {}.", p.watch.join(", ")));
    }
    if !p.fork.is_empty() {
        text.push_str(&format!(
            " Your work goes through the fork {}: push branches there and open pull requests upstream.",
            p.fork
        ));
    }
    if !p.config_repo.is_empty() {
        text.push_str(&format!(
            " Your own configuration lives in {}; you watch it too. If your workspace is the upstream seed instead, that repository is new or private: fetch or push it with your GitHub access.",
            p.config_repo
        ));
    }
    if !p.job.trim().is_empty() {
        text.push_str(&format!(" Your standing job: {}", p.job.trim()));
    }
    text
}

/// True when the box the server returned lacks the name or one of the tags we meant it to have.
fn meta_missing(b: &Sandbox, name: &str, tags: &BTreeMap<String, String>) -> bool {
    let has_tags =
        tags.iter().all(|(k, v)| b.meta.as_ref().and_then(|m| m.tags.as_ref()).and_then(|t| t.get(k)) == Some(v));
    let has_name = name.is_empty() || b.meta.as_ref().and_then(|m| m.name.as_deref()) == Some(name);
    !(has_tags && has_name)
}

/// The newest proposal in the agent's folder that reads. A file that doesn't yet (half written) is
/// passed over for an older one that does.
async fn read_proposal(access: Access) -> Result<(Option<Proposal>, String, Drafts)> {
    let all = super::manager_files::list(&access, PROPOSALS).await?;
    let mut drafts = Drafts::default();
    for (name, slot) in [("manager.yaml", &mut drafts.yaml), ("manager.diff", &mut drafts.diff)] {
        if let Some(file) = all.iter().find(|f| f.name == name) {
            let text = super::manager_files::prefix(&access, &file.path, 24_000).await?;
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
        let text = super::manager_files::prefix(&access, &file.path, 16_000).await?;
        if let Some(found) = Proposal::parse(&text) {
            trail.push_str(&format!("; {} parsed: {}", file.name, found.describe()));
            return Ok((Some(found), trail, drafts));
        }
        // Only that it didn't parse and how big it was: what it says is the agent's, not the log's.
        trail.push_str(&format!("; {} did not parse ({} bytes)", file.name, text.len()));
    }
    Ok((None, trail, drafts))
}

#[cfg(test)]
mod tests {
    use super::{Proposal, ProposalReply, Reply};
    use crate::app::{BoxRef, State};
    use crate::prefs::Prefs;
    use std::sync::Arc;

    fn reply(s: &State, found: Option<Proposal>) -> ProposalReply {
        let agent = s.shell.onboarding.agent.clone().unwrap_or_else(|| BoxRef::new("demo", "demo-api"));
        reply_for(s, agent, s.shell.onboarding.attempt, found)
    }

    impl ProposalReply {
        fn with_generation(mut self, generation: u64) -> Self {
            self.generation = generation;
            self
        }
    }

    fn reply_for(s: &State, target: BoxRef, attempt: u64, found: Option<Proposal>) -> ProposalReply {
        let generation = s.hosts[0].generation;
        ProposalReply { target, generation, attempt, result: Ok((found, String::new(), Default::default())) }
    }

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
                super::AGENT_PROMPT.to_lowercase().contains(&needed.to_lowercase()) || needed.starts_with("at most"),
                "the brief should say {needed:?}"
            );
        }
        assert!(super::AGENT_PROMPT.contains("32 policies"));
        assert!(!super::AGENT_PROMPT.contains("--bind"), "Getting started has no GitHub to hand on");
    }

    #[test]
    fn only_paths_inside_the_repository_are_copied() {
        assert_eq!(super::safe_relative("./roles/x.json"), Some("roles/x.json"));
        assert_eq!(super::safe_relative("manager.yaml"), Some("manager.yaml"));
        for bad in [
            "../x",
            "/etc/passwd",
            "a/../b",
            "",
            "a//b",
            "..\\x",
            "a\\b",
            "C:\\Windows\\x",
            "C:/x",
            "c:x",
            "a/b\0c",
            "a/\nb",
            "//server/share/x",
            ".git/config",
            ".git/hooks/pre-commit",
            "sub/.git/hooks/x",
            ".GIT/config",
            ".github/workflows/ci.yml",
            "x/.Github/Workflows/y.yml",
        ] {
            assert_eq!(super::safe_relative(bad), None, "{bad:?}");
        }
        // Other dot-files, and a name that only starts with .git, are ordinary.
        for ok in [".github/CODEOWNERS", ".gitignore", ".gitattributes", "roles/.githooks/x"] {
            assert_eq!(super::safe_relative(ok), Some(ok), "{ok:?}");
        }
        assert!(super::copy_problem(".git/config").is_some_and(|w| w.contains(".git")));
        assert!(super::copy_problem(".github/workflows/ci.yml").is_some_and(|w| w.contains("workflow")));
    }

    /// The agent's words for the name and the job are cleaned and capped where they are read.
    #[test]
    fn the_name_and_job_are_cleaned_and_capped() {
        let long = "x".repeat(1000);
        let json = serde_json::json!({"name": format!("\u{202E}my\u{7}manager{long}"), "repo": "a/b", "job": format!("do\n{long}")});
        let p = Proposal::parse(&json.to_string()).unwrap();
        assert!(p.name.starts_with("mymanager") && p.name.chars().count() == super::NAME_LIMIT, "{}", p.name);
        assert!(p.job.starts_with("do") && p.job.chars().count() == super::JOB_LIMIT);
        assert!(!p.name.chars().chain(p.job.chars()).any(|c| c.is_control() || c == '\u{202E}'));
    }

    #[test]
    fn staged_files_live_in_a_private_unpredictable_folder_that_goes_with_them() {
        let stage = || super::Staged::new(super::stage_dir().unwrap(), vec!["roles/x.json".into()]);
        let (a, b) = (stage(), stage());
        assert_ne!(a.path(), b.path(), "every staging gets its own folder");
        std::fs::create_dir_all(a.path().join("roles")).unwrap();
        std::fs::write(a.path().join("roles/x.json"), "{}").unwrap();
        // Not the name an earlier build used, which another user could have planted a link at.
        assert!(!a.path().ends_with("discobox-onboarding-demo-api"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(a.path()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "only this user can open it");
        }
        // The folder goes when the last copy does, with no call to clean it up.
        let (pa, pb) = (a.path().to_path_buf(), b.path().to_path_buf());
        let copy = a.clone();
        drop(a);
        assert!(pa.exists(), "a copy in use keeps it");
        drop(copy);
        assert!(!pa.exists(), "the last drop removes it");
        // Unless it is kept for the person, after a copy that failed.
        let kept = b.keep();
        drop(b);
        assert_eq!(kept, pb);
        assert!(pb.exists(), "a kept folder stays");
        std::fs::remove_dir_all(pb).unwrap();
    }

    /// Everything the agent listed arrives whole and unaltered, and anything that can't makes the
    /// staging fail by name instead of leaving a partial set behind.
    #[test]
    fn staging_copies_every_listed_file_whole_or_fails_by_name() {
        use crate::client::DemoClient;
        use crate::client::files::FileOp;
        let client: crate::client::SharedClient = Arc::new(DemoClient::new(false));
        let access = || crate::files::transfer::Access {
            client: client.clone(),
            project: "demo".into(),
            sandbox: "demo-manager".into(),
            progress: Arc::new(|_| {}),
        };
        let rt = crate::net::transport::runtime();
        // What the agent left in its box: text, bytes that aren't text, and one over the old
        // 256,000-byte preview limit.
        let big: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let binary = vec![0u8, 255, 128, 1, 0, 200];
        let local = tempfile::tempdir().unwrap();
        for (name, bytes) in
            [("manager.yaml", b"name: m\n".to_vec()), ("big.bin", big.clone()), ("bin.dat", binary.clone())]
        {
            std::fs::write(local.path().join(name), bytes).unwrap();
        }
        rt.block_on(async {
            for dir in ["~/.discobox", "~/.discobox/proposals", super::FILES_DIR] {
                access().request(dir, FileOp::Mkdir).await.unwrap();
            }
            let files = ["manager.yaml", "big.bin", "bin.dat"].map(|n| local.path().join(n)).to_vec();
            access().upload(files, super::FILES_DIR, false).await.unwrap();
        });
        let listed: Vec<String> = ["manager.yaml", "big.bin", "bin.dat"].map(String::from).to_vec();
        let staged = rt.block_on(super::stage_files(access(), &listed)).unwrap().unwrap();
        assert_eq!(staged.files, listed);
        assert_eq!(std::fs::read(staged.path().join("big.bin")).unwrap(), big, "a large file is whole");
        assert_eq!(std::fs::read(staged.path().join("bin.dat")).unwrap(), binary, "bytes are not made text");
        assert_eq!(std::fs::read_to_string(staged.path().join("manager.yaml")).unwrap(), "name: m\n");
        let folder = staged.path().to_path_buf();

        // One listed file is missing: nothing is staged, the file is named, and the folder is gone.
        let mut with_missing = listed.clone();
        with_missing.push("gone.md".into());
        let e = rt.block_on(super::stage_files(access(), &with_missing)).expect_err("a missing file fails");
        assert!(e.message.contains("gone.md"), "{}", e.message);
        // So is a path that isn't plain.
        let e = rt.block_on(super::stage_files(access(), &["../x".into()])).expect_err("an unsafe path fails");
        assert!(e.message.contains("../x"), "{}", e.message);
        drop(staged);
        assert!(!folder.exists());
    }

    #[test]
    fn only_a_refusal_about_the_discobox_api_makes_the_app_fall_back_to_the_sheet() {
        assert!(super::refuses_api("discoboxApi: not allowed for this caller"));
        assert!(super::refuses_api("Discobox API access is off"));
        assert!(!super::refuses_api("the pool is full"));
    }

    #[test]
    fn a_create_failure_goes_when_the_proposal_changes_and_stays_when_it_does_not() {
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        s.set_onboarding_agent(&BoxRef::new("demo", "demo-api"));
        let a = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap();
        let c = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"other","ready":true}"#).unwrap();
        s.apply_proposal(reply(&s, Some(a.clone())));
        s.shell.onboarding.create_error = Some("Couldn’t create the manager.".into());
        // Read again, nothing new (half written file, or the same proposal): the error stays.
        s.apply_proposal(reply(&s, None));
        s.apply_proposal(reply(&s, Some(a.clone())));
        assert!(s.shell.onboarding.create_error.is_some());
        // The agent rewrote the proposal: the old failure isn't about this one.
        s.apply_proposal(reply(&s, Some(c)));
        assert!(s.shell.onboarding.create_error.is_none());
    }

    fn ready() -> Proposal {
        Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap()
    }

    /// A proposal file that doesn't parse can start with anything, a credential included: the log
    /// says it didn't parse and how big it was, not how it starts.
    #[test]
    fn an_unreadable_proposal_is_logged_by_size_not_by_its_words() {
        use crate::client::files::FileOp;
        let client: crate::client::SharedClient = Arc::new(crate::client::DemoClient::new(false));
        let access = || crate::files::transfer::Access {
            client: client.clone(),
            project: "demo".into(),
            sandbox: "demo-manager".into(),
            progress: Arc::new(|_| {}),
        };
        let rt = crate::net::transport::runtime();
        let local = tempfile::tempdir().unwrap();
        std::fs::write(local.path().join("draft.json"), "hunter2-correct-horse is not json").unwrap();
        let trail = rt.block_on(async {
            for dir in ["~/.discobox", super::PROPOSALS] {
                let _ = access().request(dir, FileOp::Mkdir).await;
            }
            access().upload(vec![local.path().join("draft.json")], super::PROPOSALS, true).await.unwrap();
            super::read_proposal(access()).await.unwrap()
        });
        assert!(trail.0.is_none() && trail.1.contains("draft.json did not parse (33 bytes)"), "{}", trail.1);
        assert!(!trail.1.contains("hunter2"), "{}", trail.1);
    }

    fn two_computers() -> State {
        let lab = crate::app::Host::new(
            "lab",
            "Lab",
            "demo://",
            true,
            std::sync::Arc::new(crate::client::DemoClient::new(false)),
        );
        let mut s = State::new(vec![crate::hosts::demo(), lab], Prefs::default());
        s.jobs.set_inline(true);
        s.connect_all();
        s.tick(0.0);
        s.tick(0.0);
        s
    }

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
        let wider =
            Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["a/b","a/c"],"job":"j","ready":true}"#).unwrap();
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
        s.apply_manager_created(super::CreatedReply {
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
        let narrow =
            Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["a/b","a/c"],"job":"j","ready":true}"#).unwrap();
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
        let wide =
            Proposal::parse(r#"{"name":"m","repo":"a/b","watch":["a/b","a/c"],"job":"j","ready":true}"#).unwrap();
        let narrow = Proposal::parse(r#"{"name":"m","repo":"a/b","job":"j","ready":true}"#).unwrap();
        s.apply_proposal(reply_for(&s, a.clone(), s.shell.onboarding.attempt, Some(wide.clone())));
        s.shell.onboarding.github.choice = Choice::Paste;
        let source = s.onboarding_source().unwrap();
        s.shell.onboarding.creating = true;
        // The narrower proposal is read while the create for the wide one is in flight.
        s.apply_proposal(reply_for(&s, a.clone(), s.shell.onboarding.attempt, Some(narrow)));
        s.apply_manager_created(super::CreatedReply {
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

    fn started_on(s: &State, host: &str, result: crate::client::Result<crate::model::Sandbox>) -> Reply {
        Reply {
            host: host.into(),
            harness: "demo-harness".into(),
            generation: s.host(host).unwrap().generation,
            with_api: true,
            picks: s.shell.onboarding.picks,
            result,
        }
    }

    fn tagged_boxes(s: &State, host: &str) -> usize {
        s.host(host).unwrap().boxes.iter().filter(|b| b.tag(super::TAG).is_some()).count()
    }

    /// Start confirmed a computer and a harness: a refusal that makes the app try the old way
    /// retries on those, not on whatever step 1 shows by then; and a box that finishes after the
    /// person picked another computer doesn't take their choice or the screen.
    #[test]
    fn start_keeps_the_computer_that_was_confirmed() {
        let mut s = two_computers();
        for host in ["demo", "lab"] {
            s.mark_check_passed(host, "demo-harness");
        }
        // Started on demo; meanwhile the person picks lab.
        let refused = crate::client::ClientError::new("discoboxApi: not allowed for this caller");
        let started = started_on(&s, "demo", Err(refused));
        s.choose_onboarding_computer("lab");
        s.apply_onboarding(started);
        for t in 0..4 {
            s.tick(f64::from(t));
        }
        assert_eq!((tagged_boxes(&s, "demo"), tagged_boxes(&s, "lab")), (1, 0), "the retry stayed on demo");
        // And that box, finishing for the computer they left, doesn't move their choice.
        assert_eq!(s.prefs.shell_onboarding_computer.as_deref(), Some("lab"));
        assert!(s.shell.onboarding.agent.is_none(), "nor the conversation");

        // A computer picked while its harnesses are still loading is not swapped for another's.
        let mut s = two_computers();
        s.mark_check_passed("demo", "demo-harness");
        s.choose_onboarding_computer("lab");
        s.shell.forget_configs("lab");
        assert!(s.onboarding_harness().is_none(), "lab's harnesses aren't read yet: nothing from demo is offered");
    }

    /// The remembered computer is offline, so Start was offered and made on the connected one: its
    /// success opens the box it made. Only a choice made since the Start moves it aside.
    #[test]
    fn a_start_on_the_fallback_computer_opens_its_box() {
        let mut s = two_computers();
        s.mark_check_passed("demo", "demo-harness");
        // The remembered computer isn't the one the person is looking at, and nothing was picked.
        s.prefs.shell_onboarding_computer = Some("lab".into());
        let made = s.host("demo").unwrap().boxes[0].clone();
        let reply = started_on(&s, "demo", Ok(made.clone()));
        s.apply_onboarding(reply);
        assert_eq!(s.shell.onboarding.agent, Some(BoxRef::new("demo", &made.id)), "its box is the conversation");
        assert!(
            matches!(s.shell.page, crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Agent)),
            "and it is showing: {:?}",
            s.shell.page
        );
        // A pick made after the Start began leaves it where it is.
        let mut s = two_computers();
        s.mark_check_passed("demo", "demo-harness");
        let reply = started_on(&s, "demo", Ok(made));
        s.choose_onboarding_computer("lab");
        s.apply_onboarding(reply);
        assert!(s.shell.onboarding.agent.is_none(), "not taken over");
    }

    /// One manager's upload answering after the conversation moved on is not the next one's: it
    /// leaves the staged files and the copying flag of the conversation on screen alone, and when
    /// it failed its files are kept.
    #[test]
    fn an_upload_for_a_conversation_that_was_left_touches_nothing_of_this_one() {
        let (a, b) = (BoxRef::new("demo", "demo-api"), BoxRef::new("demo", "demo-ui"));
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        s.set_onboarding_agent(&a);
        let first = s.shell.onboarding.attempt;
        s.set_onboarding_agent(&b);
        // B's own manager is made and its files wait to be copied.
        let mine = super::Staged::new(super::stage_dir().unwrap(), vec!["m.md".into()]);
        s.shell.onboarding.staged = Some(mine.clone());
        s.shell.onboarding.copying = true;
        // A's upload fails after the switch.
        let theirs_dir = super::stage_dir().unwrap();
        std::fs::write(theirs_dir.path().join("t.md"), "x").unwrap();
        let theirs = super::Staged::new(theirs_dir, vec!["t.md".into()]);
        let theirs_path = theirs.path().to_path_buf();
        s.apply_onboarding_files(super::FilesReply {
            host: "demo".into(),
            generation: s.hosts[0].generation,
            manager: BoxRef::new("demo", "demo-manager"),
            attempt: first,
            staged: theirs.clone(),
            result: Err(crate::client::ClientError::new("no room")),
        });
        drop(theirs);
        assert_eq!(s.shell.onboarding.staged.as_ref(), Some(&mine), "this conversation's files are not consumed");
        assert!(s.shell.onboarding.copying, "and its upload is still its own");
        assert!(s.shell.onboarding.files_note.is_none(), "no result of theirs is shown against it");
        assert!(theirs_path.join("t.md").exists(), "their files are kept");
        assert!(s.notice.as_ref().is_some_and(|(n, _)| n.contains(&theirs_path.display().to_string())));
        let _ = std::fs::remove_dir_all(theirs_path);
    }

    /// A reconnect while a proposal read is in flight drops that read's reply; the marker for it
    /// must go too, or polling stops for good (in this conversation and the next).
    #[test]
    fn a_reconnect_during_a_proposal_read_does_not_stop_proposal_polling() {
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        s.jobs.set_inline(true);
        s.connect_all();
        s.tick(0.0);
        s.tick(0.0);
        let id = s.hosts[0].boxes.iter().find(|b| b.has_running_runtime()).expect("a running box").id.clone();
        let agent = BoxRef::new("demo", &id);
        s.set_onboarding_agent(&agent);
        let (generation, attempt) = (s.hosts[0].generation, s.shell.onboarding.attempt);
        // A read is in flight on this connection...
        s.shell.onboarding.proposal_reading = Some((agent.clone(), generation, attempt));
        // ...and the computer reconnects before it answers.
        s.hosts[0].generation += 1;
        s.apply_proposal(reply_for(&s, agent.clone(), attempt, None).with_generation(generation));
        assert_eq!(s.hosts[0].generation, generation + 1);
        // Its reply is dropped as stale, yet polling goes on: the next tick reads again.
        s.tick_onboarding(1_000.0);
        let reading = s.shell.onboarding.proposal_reading.clone();
        assert_eq!(
            reading,
            Some((agent, generation + 1, attempt)),
            "a read on the new connection started: {reading:?}"
        );
        // Even if its reply never comes at all, the marker of a read on an ended connection goes.
        let agent = s.shell.onboarding.agent.clone().unwrap();
        s.shell.onboarding.proposal_reading = Some((agent.clone(), generation, attempt));
        s.shell.onboarding.proposal_next = 0.0;
        s.tick_onboarding(2_000.0);
        assert_eq!(s.shell.onboarding.proposal_reading, Some((agent, generation + 1, attempt)));
    }

    /// A proposal read on one box, then the conversation moves to another: nothing of the first
    /// is kept, and its late answer is not the second's.
    #[test]
    fn a_proposal_belongs_to_the_box_it_was_read_from() {
        let (a, b) = (BoxRef::new("demo", "demo-api"), BoxRef::new("demo", "demo-ui"));
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        s.set_onboarding_agent(&a);
        let first = s.shell.onboarding.attempt;
        s.apply_proposal(reply_for(&s, a.clone(), first, Some(ready())));
        s.shell.onboarding.sheet = true;
        s.shell.onboarding.sheet_seen = Some("x".into());
        s.shell.onboarding.github.token.replace_text("pasted");
        assert!(s.shell.onboarding.proposal.is_some());

        s.set_onboarding_agent(&b);
        let o = &s.shell.onboarding;
        assert!(o.proposal.is_none() && !o.sheet && o.sheet_seen.is_none(), "the proposal doesn't cross");
        assert!(o.github.token.text.is_empty(), "nor does a pasted token");
        assert_ne!(o.attempt, first);

        // A read that was in flight for the first box lands after the switch.
        s.apply_proposal(reply_for(&s, a.clone(), first, Some(ready())));
        assert!(s.shell.onboarding.proposal.is_none(), "a late answer for the old attempt is dropped");
        // The same box asked again under the old attempt number is dropped too.
        s.apply_proposal(reply_for(&s, b.clone(), first, Some(ready())));
        assert!(s.shell.onboarding.proposal.is_none());
        let now = s.shell.onboarding.attempt;
        s.apply_proposal(reply_for(&s, b.clone(), now, Some(ready())));
        assert!(s.shell.onboarding.proposal.is_some(), "the current conversation's answer lands");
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
        let live: Vec<_> = s.hosts[0].boxes.iter().filter(|b| !b.is_archived()).map(|b| b.id.clone()).collect();
        let (a, b) = (BoxRef::new("demo", &live[0]), BoxRef::new("demo", &live[1]));
        s.set_onboarding_agent(&a);
        let source = s.onboarding_source().unwrap();
        s.shell.onboarding.creating = true;
        s.set_onboarding_agent(&b);
        s.apply_proposal(reply_for(&s, b.clone(), s.shell.onboarding.attempt, Some(ready())));
        let selected = s.selected.clone();
        let page = s.shell.page;

        let p = ready();
        let dir = super::stage_dir().unwrap();
        std::fs::write(dir.path().join("x.md"), "edited").unwrap();
        let staged = super::Staged::new(dir, vec!["x.md".into()]);
        let folder = staged.path().to_path_buf();
        let mut made = s.hosts[0].boxes[0].clone();
        made.id = "demo-new-manager".into();
        made.meta = Some(crate::model::Metadata {
            name: Some(p.name.clone()),
            tags: Some(super::manager_tags(&p)),
            ..Default::default()
        });
        s.apply_manager_created(super::CreatedReply {
            host: "demo".into(),
            generation: s.hosts[0].generation,
            source,
            proposal: p,
            staged: Some(staged),
            made: Some(("sec_x".into(), "github-a-b".into())),
            left_behind: Vec::new(),
            result: Ok(made),
        });

        assert!(
            !s.pending_actions.iter().any(|(_, act)| act == "archive"),
            "nothing is archived: the source may hold the only copy of the edits: {:?}",
            s.pending_actions
        );
        let (note, _) = s.notice.clone().expect("it says what was made");
        assert!(note.contains("The manager m was made") && note.contains("github-a-b"), "{note}");
        assert!(note.contains(&folder.display().to_string()), "and where the files are: {note}");
        assert!(folder.join("x.md").exists(), "the files were kept, not removed with the reply");
        let _ = std::fs::remove_dir_all(&folder);
        let _ = a;
        let o = &s.shell.onboarding;
        assert!(o.created.is_none() && o.proposal.is_some(), "the current conversation is untouched");
        assert_eq!((s.selected.clone(), s.shell.page), (selected, page), "and the screen stays where it was");
    }

    #[test]
    fn a_whole_proposal_is_ready_to_create() {
        let p = Proposal::parse(r#"{"name":"obot-manager","repo":"obot-platform/obot","job":"Triage issues","factory":"discobox-ai/factory"}"#)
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
            assert!(super::PROMPT.contains(needle), "the prompt never says {needle}");
        }
    }
    /// The edited files go where the manager's source was checked out, which the source layer
    /// names in lowercase (`Manager_Config` is `/workspace/manager-config`).
    #[test]
    fn edited_files_go_to_the_checkout_the_source_layer_made() {
        let url = "https://github.com/acme/Manager_Config.git";
        assert_eq!(crate::app::onboarding::checkout_dir(None, Some(url)), "/workspace/manager-config");
        assert_eq!(
            crate::app::onboarding::checkout_dir(None, Some("acme/Manager_Config/")),
            "/workspace/manager-config"
        );
        // What the box recorded wins.
        let recorded = serde_json::json!({"destination": {"directory": "/workspace/elsewhere"}});
        assert_eq!(crate::app::onboarding::checkout_dir(Some(&recorded), Some(url)), "/workspace/elsewhere");
        // A recorded directory outside the workspace is not trusted.
        let wild = serde_json::json!({"destination": {"directory": "/etc"}});
        assert_eq!(crate::app::onboarding::checkout_dir(Some(&wild), Some(url)), "/workspace/manager-config");
        assert_eq!(crate::app::onboarding::checkout_dir(None, None), "/workspace/manager");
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
        assert_eq!(crate::app::onboarding::seed_slug("factory-demo"), seed);
        assert_eq!(crate::app::onboarding::seed_slug(" `Factory-Demo`. "), seed);
        assert_eq!(
            crate::app::onboarding::source_choice(&proposal("factory-demo", "me/new-config")),
            (Some("me/new-config".to_owned()), seed.clone())
        );
        assert_eq!(crate::app::onboarding::source_choice(&proposal("factory-demo", "")), (seed.clone(), seed));
        assert_eq!(
            crate::app::onboarding::source_choice(&proposal("acme/fork", "")),
            (Some("acme/fork".to_owned()), Some("acme/fork".to_owned()))
        );
        assert_eq!(crate::app::onboarding::source_choice(&proposal("", "")), (None, None));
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
        let live: Vec<_> = s.hosts[0].boxes.iter().filter(|b| !b.is_archived()).map(|b| b.id.clone()).collect();
        let (agent, other) = (BoxRef::new("demo", &live[0]), BoxRef::new("demo", &live[1]));
        s.set_onboarding_agent(&agent);
        s.apply_proposal(reply_for(&s, agent.clone(), s.shell.onboarding.attempt, Some(ready())));
        let source = s.onboarding_source().unwrap();
        s.shell.onboarding.creating = true;
        let p = ready();
        let dir = super::stage_dir().unwrap();
        std::fs::write(dir.path().join("x.md"), "edited").unwrap();
        let staged = super::Staged::new(dir, vec!["x.md".into()]);
        let folder = staged.path().to_path_buf();
        let mut made = s.hosts[0].boxes[0].clone();
        made.id = other.id.clone();
        made.meta = Some(crate::model::Metadata {
            name: Some(p.name.clone()),
            tags: Some(super::manager_tags(&p)),
            ..Default::default()
        });
        s.apply_manager_created(super::CreatedReply {
            host: "demo".into(),
            generation: s.hosts[0].generation,
            source,
            proposal: p,
            staged: Some(staged.clone()),
            made: None,
            left_behind: Vec::new(),
            result: Ok(made),
        });
        assert!(!s.pending_actions.iter().any(|(_, a)| a == "archive"), "not archived before the upload");
        assert!(s.shell.onboarding.pending_archive.is_some());
        // The upload's answer comes over a connection that has since been replaced: still taken.
        s.shell.onboarding.copying = true;
        let attempt = s.shell.onboarding.attempt;
        s.apply_onboarding_files(super::FilesReply {
            host: "demo".into(),
            generation: s.hosts[0].generation + 7,
            manager: other.clone(),
            attempt,
            staged: staged.clone(),
            result: Ok(1),
        });
        assert!(!s.shell.onboarding.copying, "settled");
        assert!(s.pending_actions.iter().any(|(b, a)| a == "archive" && *b == agent), "now it is archived");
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
        let live: Vec<_> = s.hosts[0].boxes.iter().filter(|b| !b.is_archived()).map(|b| b.id.clone()).collect();
        let (a, b) = (BoxRef::new("demo", &live[0]), BoxRef::new("demo", &live[1]));
        s.set_onboarding_agent(&a);
        let dir = super::stage_dir().unwrap();
        std::fs::write(dir.path().join("x.md"), "edited").unwrap();
        let staged = super::Staged::new(dir, vec!["x.md".into()]);
        let folder = staged.path().to_path_buf();
        s.shell.onboarding.staged = Some(staged);
        s.shell.onboarding.creating = true; // the manager's box exists and is being named
        s.set_onboarding_agent(&b);
        assert!(folder.join("x.md").exists(), "the folder survives the switch");
        let note = s.notice.as_ref().map(|n| n.0.clone()).unwrap_or_default();
        assert!(note.contains(&folder.display().to_string()), "and the person is told where: {note}");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
