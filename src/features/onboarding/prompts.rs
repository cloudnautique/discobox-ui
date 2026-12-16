use super::*;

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
You can't create managers or tasks or grant access: Discobox creates the manager the person confirms, as them.";

/// What the onboarding box's agent is asked when it may create boxes itself (`discoboxApi`): it
/// sets the manager up and makes it, and Discobox only shows what it drafted. The calls are all
/// here because a real agent does only what it is told. Upstream is `discobox-ai/manager`.
pub const AGENT_PROMPT: &str = "You are helping the person set up a Discobox manager. A manager is a long-lived agent \
that watches GitHub repositories and runs tasks. Its source is its OWN COPY of \
https://github.com/discobox-ai/manager (read its README.md, manager.yaml, roles/README.md and \
.agents/skills/start/SKILL.md first), with the person's own manager.yaml. Have a short, friendly conversation, one \
question at a time, and wait for each answer. Ask, in this order, offering sensible defaults from the upstream \
manager.yaml:\n\
1. What to call this manager. Its repository is <owner>/manager-<name> (ask for the GitHub owner; the name is lowercase \
letters, digits and dashes). It is a copy, not a GitHub fork, because an account holds only one fork of a repository: \
keep discobox-ai/manager as the `upstream` remote. It is usually PRIVATE. The manager's own repository goes in `repos:` \
too, because it pushes to itself.\n\
2. The repositories to watch (one or more): owner/name, defaultBranch, and whether each is private.\n\
3. The GitHub account its tasks push from (github.forkOwner).\n\
4. The owner and any co-owners (login and numeric id).\n\
5. The tasks it starts: harness, pools and limits. The manager's own harness is fixed to claude-code, because its start skill \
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
When the person has agreed, ask 'Create it?' and wait for a yes. Then, with the Discobox API from inside this task: \
(a) create the manager from the PUBLIC upstream source: `discobox run -d --discobox-api --no-project-skills -H \
claude-code --name <name> --tag manager https://github.com/discobox-ai/manager@main -p '<first prompt>'`, where the \
first prompt is: 'Your home repository <owner>/manager-<name> does not exist yet. The files in this workspace are \
yours, already edited for it. Do not run /start yet. Send ONE access request with roles/manager-request.json and \
roles/github-create-repo.json together, and wait for the owner to approve it in Needs you. Then create \
<owner>/manager-<name> as a PRIVATE repository (POST /user/repos, or /orgs/<owner>/repos), keep the current remote as \
upstream, add the new repository as origin (this task has no GitHub origin: its discobox remote is fetch-only), commit and \
push main, and run /start.'; (b) wait until it runs, then copy your edited files into it with the files API, which a task \
may do for a manager it leads: `discobox cp -p <file> <id>:/workspace/manager/<file>` for manager.yaml, \
roles/manager-request.json, roles/github-create-repo.json, roles/github-push.json and each skill you changed, keeping \
their paths; (c) check with `discobox ls -o json` that it still runs; (d) `discobox release <id>`, so the manager belongs \
to the person and is not led by this task; after that you can no longer read its terminal or archive it; (e) check \
with `discobox ls -o json` that it still runs with no parent; (f) set \"ready\": true and \"created\": \"<id>\" in \
proposal.json and tell the person the manager has asked for GitHub access, which they approve once in Needs you; \
(g) archive yourself: `discobox rm` of the id in /etc/discobox/sandbox.json.";

/// Tags on a manager: `manager`, and the factory and repository it works on.
pub(super) fn manager_tags(p: &Proposal) -> BTreeMap<String, String> {
    let mut tags = BTreeMap::from([
        (crate::features::managers::MANAGER_TAG.to_owned(), String::new()),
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
pub(super) fn manager_prompt(p: &Proposal) -> String {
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
