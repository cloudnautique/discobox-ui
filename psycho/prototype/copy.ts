// The prototype's words: option lists, the assessment's script, and how ages, expiries and
// access are said. The model (src/ui/psycho/prototype.rs) carries indices, ids and ages in
// seconds; everything a person reads is built here or in the views.
import type { Access, ApprovalModel, Beat, BoxItem, ConnectionsModel, Job, ManagerModel, TaskModel, Topic } from "../model";

/** Grant lifetimes, as `DURATION_HOURS` in src/app/prototype.rs. */
export const DURATIONS = ["1 hour", "8 hours", "24 hours", "30 days"];

export const SCHEDULES = ["Every day at 09:00", "Weekdays at 09:00", "Mondays at 09:00"];

/** The jobs setup offers: title, what it does, and a tag. */
export const JOBS: [string, string, string?][] = [
  ["Triage new issues", "Labels new issues, asks for missing details, and flags duplicates. Never closes anything without asking.", "Suggested"],
  ["Keep pull requests moving", "Nudges reviewers on PRs waiting more than a few days and rebases its own branches."],
  ["Watch CI on main", "When main goes red, finds the change that broke it and opens an issue."],
  ["Write my own", "Describe the job in your own words. It becomes the manager’s standing prompt."],
];

/** What the first report suggests: title, what it does, and when it runs. */
export const SUGGESTIONS: [string, string, string][] = [
  ["Nudge reviews over 7 days", "Pings the requested reviewers on Mondays and Thursdays.", "Mon, Thu · 09:00"],
  ["Triage new issues daily", "Labels and asks for repro details.", "Every day · 09:00"],
  ["Clean up stale issues", "Weekly. Proposes closes and asks you first.", "Mondays · 09:00"],
];

/** Factory repos setup offers: the repo, what it is, and a tag. The demo one is public; the
 * team one is private, so it needs a credential to clone (`factory_private` in prototype.rs).
 * `discobox-ai/factory-demo` is a placeholder name. */
export const FACTORIES: [string, string, string][] = [
  ["discobox-ai/factory-demo", "Works on one repository: assesses it first, then runs the job you pick. Public.", "Suggested"],
  ["acme/factory", "Your team’s factory. Private, so Discobox needs a credential to clone it.", "Private"],
];

/** The agents a harness runs: name, what signs it in, and its API key's provider
 * (`AGENT_KEYS` in prototype.rs). Only the agent's own CLI runs; Discobox doesn't wrap it. */
export const AGENTS: { name: string; by: string; account: string; key: string; cli: string; version: string }[] = [
  { name: "Claude Code", by: "Anthropic", account: "Sign in with your Claude account", key: "Anthropic API key", cli: "claude", version: "2.1.4" },
  { name: "Codex", by: "OpenAI", account: "Sign in with ChatGPT", key: "OpenAI API key", cli: "codex", version: "0.58.0" },
  { name: "Gemini CLI", by: "Google", account: "Sign in with Google", key: "Gemini API key", cli: "gemini", version: "0.14.0" },
];

export function agentName(index: number): string {
  return AGENTS[index]?.name ?? "the agent";
}

/** What the harness check runs, one step at a time (`CHECK_COUNT` in prototype.rs). */
export function checks(agent: number, computer: string): [string, string][] {
  const a = AGENTS[agent] ?? AGENTS[0]!;
  return [
    [`Start the onboarding box on ${computer}`, "onboarding · running"],
    [`Install ${a.name}`, `${a.cli} ${a.version}`],
    ["Sign in", "signed in"],
    ["Ask it to say hello", "“Hello. Ready when you are.”"],
  ];
}

/** Repositories the demo computer has seen, offered as suggestions (`AGENT_REPOS` in prototype.rs). */
export const AGENT_REPOS = ["acme/web", "acme/terraform-provider-acme", "acme/docs"];

/** What the agent can dig into after its report, in `Topic::ALL` order: the suggestion, and what
 * it digs with. */
export const TOPICS: { topic: Topic; ask: string; tool: string; dig: string }[] = [
  { topic: "ci", ask: "Dig into the CI reruns", tool: "github · actions runs --failed", dig: "38 runs on main · 9 reruns · logs of 4 failures" },
  { topic: "issues", ask: "Help me get on top of the issues", tool: "github · issues --no-label", dig: "63 open · 21 untouched for 30 days · 12 unlabelled" },
  { topic: "pulls", ask: "Get the stale pull requests moving", tool: "github · pulls --review-requested", dig: "14 open · 5 waiting on review for 7+ days" },
];

/** The report's numbers for the demo repository. */
export const REPORT = {
  issues: { open: 63, stale: 21, unlabelled: 12, newThisWeek: 7 },
  pulls: { open: 14, waiting: 5, oldest: "19 days", drafts: 3 },
  ci: { runs: 38, green: "84%", reruns: 9, flaky: "api › pagination › next page token", flakyFails: 4, slowest: "e2e (macOS)", slowestTime: "18 min" },
};

/** A line of the onboarding conversation. `card` lines are what the agent raises in Discobox
 * for the user to act on; `report` is its report on the repository. */
export type ChatLine =
  | { who: "you" | "agent"; text: string }
  | { who: "tool"; tool: string; text: string }
  | { who: "card"; card: "read" | "github" | "boxes" | "box"; text: string }
  | { who: "report"; repo: string; limited: boolean };

const READS: [string, string][] = [
  ["github · issues --state open", `${REPORT.issues.open} open · ${REPORT.issues.unlabelled} unlabelled`],
  ["github · pulls --state open", `${REPORT.pulls.open} open · ${REPORT.pulls.drafts} drafts`],
  ["github · actions runs --branch main", `${REPORT.ci.runs} runs in 14 days · ${REPORT.ci.reruns} reruns`],
];

/** The words for what was said (`Beat` in prototype.rs). The tools are the app's actions and
 * GitHub's, as the onboarding agent would call them (docs/design/onboarding/TODO.md). */
export function beatLines(b: Beat, agent: string, computer: string): ChatLine[] {
  switch (b.kind) {
    case "hello": return [{ who: "agent", text: `Hi, I’m ${agent}, running in a box on ${computer}. I’ll get you set up by looking at real work with you. What repository or project should we start with? A GitHub URL or owner/repo is fine.` }];
    case "you": return [{ who: "you", text: b.text }];
    case "notRepo": return [{ who: "agent", text: "I couldn’t tell which repository that is. Give me owner/repo or its GitHub URL, or pick one this computer has seen." }];
    case "lookup": return [{ who: "tool", tool: "github · repos get", text: `${b.repo} · private · default branch main` }];
    case "askRead": return [
      { who: "agent", text: `${b.repo} is private, so I need read access before I can look. I’m asking for read-only: code, issues, pull requests and CI runs, nothing I can change. You approve it in Discobox; I never see your token, only a stand-in that works on ${b.repo}. Deny it and I’ll work from what’s public.` },
      { who: "card", card: "read", text: `Read ${b.repo}` },
    ];
    case "read": {
      const [tool, text] = READS[b.what] ?? ["", ""];
      return [{ who: "tool", tool, text: b.limited ? "public data only" : text }];
    }
    case "report": return [{ who: "report", repo: b.repo, limited: b.limited }];
    case "askGoal": return [{ who: "agent", text: `The thing that stands out is CI: ${REPORT.ci.reruns} reruns on main in two weeks, and ${REPORT.ci.flakyFails} of them are the same test. What would you like to do? I can dig into that, get on top of the issues, or move the stale pull requests. Or tell me what slows you down.` }];
    case "notGoal": return [{ who: "agent", text: "I’m not sure where to start with that. In this demo I can dig into CI, the issues, or the pull requests. Which is closest?" }];
    case "dig": {
      const t = TOPICS.find((x) => x.topic === b.topic) ?? TOPICS[0]!;
      return [{ who: "tool", tool: t.tool, text: t.dig }];
    }
    case "finding": return [{ who: "agent", text: finding(b.topic, b.limited) }];
    case "propose": return [
      { who: "agent", text: `I can keep at this for you. I’d set up a manager, ${b.name}: a box of its own on ${computer} that keeps running after we’re done. ${standing(b.topic)} Each fix runs in a worker box under it, and it asks you before anything risky. Shall I set it up?` },
      { who: "card", card: "box", text: b.name },
    ];
    case "created": return [{ who: "tool", tool: "discobox · create_box", text: `${b.name} · from discobox-ai/factory-demo · cloning` }];
    case "askAccess": return [
      { who: "agent", text: `It needs two things I can’t grant. GitHub, to push branches and open and review pull requests on ${b.repo}; its workers borrow the same stand-in. And the Discobox API, to start and stop its own worker boxes; they begin with no credentials and ask, like I did.` },
      { who: "card", card: "github", text: `GitHub · push and review on ${b.repo}` },
      { who: "card", card: "boxes", text: "Discobox API · its own worker boxes" },
    ];
    case "started": return [{ who: "tool", tool: "discobox · start_manager", text: `${b.name} · running` }];
    case "wrap": return [{ who: "agent", text: `${b.name} is running. ${wrap(b.topic)} Its page shows what it’s doing, and anything that needs you lands in your Inbox. I’m still here if you want to look at something else.` }];
    case "later": return [{ who: "agent", text: "Noted. In the real app I’d pick that up from here; this demo’s conversation ends at the manager." }];
  }
}

function finding(topic: Topic, limited: boolean): string {
  const caveat = limited ? " (From public data only, so I couldn’t read the private logs.)" : "";
  switch (topic) {
    case "ci": return `Four of the nine reruns are “${REPORT.ci.flaky}”: it times out waiting on a fixture when the macOS runner is slow, then passes on retry. The other five are network blips in dependency install. The flaky test costs about ${REPORT.ci.slowestTime} each time, since it sits in ${REPORT.ci.slowest}.${caveat}`;
    case "issues": return `${REPORT.issues.stale} issues haven’t been touched in 30 days, and ${REPORT.issues.unlabelled} have no label, so nobody owns them. About a third look like duplicates of three bugs.${caveat}`;
    case "pulls": return `${REPORT.pulls.waiting} pull requests are waiting on review for over a week; the oldest is ${REPORT.pulls.oldest}. Two are blocked on the same flaky CI job.${caveat}`;
  }
}

function standing(topic: Topic): string {
  switch (topic) {
    case "ci": return "It would open a PR that fixes the flaky test, then watch CI on main and chase each new failure.";
    case "issues": return "It would label and triage new issues every morning, and propose closing duplicates for you to approve.";
    case "pulls": return "It would nudge reviewers on PRs waiting more than a few days, and rebase its own branches.";
  }
}

function wrap(topic: Topic): string {
  switch (topic) {
    case "ci": return "Its first job is the flaky pagination test; expect a pull request shortly.";
    case "issues": return "It starts with the unlabelled issues.";
    case "pulls": return "It starts with the five waiting on review.";
  }
}

/** The suggestions offered while the agent listens. */
export function agentChoices(phase: string): string[] {
  switch (phase) {
    case "repo": return AGENT_REPOS;
    case "goal": return TOPICS.map((t) => t.ask);
    default: return [];
  }
}

/** Repositories the demo computer has seen. */
export const RECENT = ["acme/terraform-provider-acme", "acme/infra-live", "acme/docs"];

/** The first assessment's steps; 1 and 2 read pull requests and issues, and need GitHub. */
export const STEPS = [
  "Clone the repository",
  "Read open pull requests",
  "Read open issues",
  "Look at how labels are used",
  "Find what’s going stale",
  "Write the report",
];
/** What each step found, and how many items it works through. */
const FOUND = ["412 MB · 14 s", "14 found", "63 found", "27 labels", "21 stale", ""];
const ITEMS = [0, 14, 63, 0, 0, 0];

export function needsGithub(step: number): boolean {
  return step === 1 || step === 2;
}

export type StepState = "done" | "now" | "waiting" | "skipped" | "next";

export function stepState(i: number, a: { step: number; waiting: boolean; limited: boolean }): StepState {
  if (a.limited && needsGithub(i)) return "skipped";
  if (i < a.step) return "done";
  if (i === a.step) return a.waiting ? "waiting" : "now";
  return "next";
}

export function stepDetail(i: number, state: StepState, percent: number): string {
  if (state === "skipped") return "Skipped: no GitHub access";
  if (state === "waiting") return "Waiting for GitHub access";
  if (state === "done") return FOUND[i] ?? "";
  const n = ITEMS[i] ?? 0;
  return state === "now" && n > 0 ? `${Math.floor((percent / 100) * n)} of ${n}` : "";
}

/** What the agent's terminal shows during a step. */
export function agentLog(step: number, waiting: boolean): string[] {
  switch (step) {
    case 0: return ["› git clone --filter=blob:none …", "› Resolving deltas: 81%"];
    case 1: return waiting
      ? ["› gh pr list --state open", "› needs GitHub access: asked you"]
      : ["› gh pr list --state open --json number,reviewDecision,updatedAt"];
    case 2: return ["› gh issue list --state open --limit 100 --json number,labels,updatedAt", "› Reading #1190 “Provider panics on empty tags block”…"];
    case 3: return ["› gh label list --json name,description", "› 9 labels unused for a year"];
    default: return ["› Writing report.md"];
  }
}

// ── Boxes and computers, from the `boxes` and `connections` area models ─────────────────────

/** The computer the prototype runs on: the one demo computer. */
export function computerName(m: { connections: ConnectionsModel }): string {
  return m.connections.computers[0]?.name ?? "Demo computer";
}

export function boxRunning(b: BoxItem): boolean {
  return b.lifecycle === "running";
}

export function boxAttention(b: BoxItem): boolean {
  return b.light === "attention" || b.light === "error";
}

// ── Saying things ───────────────────────────────────────────────────────────────────────────

export function ago(seconds: number): string {
  if (seconds < 10) return "just now";
  if (seconds < 60) return `${seconds} s ago`;
  const min = Math.floor(seconds / 60);
  return min < 60 ? `${min} min ago` : `${Math.floor(min / 60)} h ago`;
}

/** `terraform-manager` → `tm`. */
export function initials(name: string): string {
  const parts = name.split(/[-_ ]/).filter((p) => p !== "");
  return parts.slice(0, 2).map((p) => p.charAt(0)).join("").toLowerCase();
}

export function expiry(hours: number | undefined): string {
  if (hours === undefined) return "No expiry";
  if (hours < 48) return `In ${hours} ${hours === 1 ? "hour" : "hours"}`;
  return `In ${Math.round(hours / 24)} days`;
}

/** Expiring within a day: worth a second look. */
export function expiresSoon(hours: number | undefined): boolean {
  return hours !== undefined && hours <= 24;
}

/** `Read code, pull requests and issues on acme/web`. */
export function accessText(access: Access, repo: string): string {
  switch (access) {
    case "readRepo": return `Read code, pull requests and issues on ${repo}`;
    case "editLabels": return `Edit labels on ${repo}`;
    case "pushReview": return `Push branches, open pull requests and review them on ${repo}`;
    case "manageBoxes": return "Create, start and stop its own worker boxes";
  }
}

/** The lower-case phrase, for sentences: `can edit labels on acme/web`. */
export function accessVerb(access: Access, repo: string): string {
  const t = accessText(access, repo);
  return t.charAt(0).toLowerCase() + t.slice(1);
}

export function accessRoute(access: Access, repo: string): string {
  switch (access) {
    case "readRepo": return `GET  api.github.com/repos/${repo}/**`;
    case "editLabels": return `PATCH  api.github.com/repos/${repo}/labels/**`;
    case "pushReview": return `GET, POST, PATCH, PUT  api.github.com/repos/${repo}/** · github.com/${repo}.git`;
    case "manageBoxes": return "Discobox API  /agent/sandboxes/** · only boxes it creates";
  }
}

export function grantText(g: { duration: number; share: boolean }): string {
  return `${DURATIONS[g.duration] ?? ""}${g.share ? " · shared with workers" : ""}`;
}

export function approvalTitle(a: ApprovalModel, manager: string): string {
  if (a.access === "manageBoxes") return `${a.boxName} wants to run worker boxes`;
  return a.delegated ? `${a.boxName} wants GitHub access from ${manager}` : `${a.boxName} wants to use GitHub`;
}

/** The short form, for the sidebar. */
export function approvalShort(a: ApprovalModel): string {
  if (a.access === "manageBoxes") return "Approve Discobox API";
  return a.delegated ? "Approve GitHub sharing" : "Approve GitHub access";
}

export function jobTitle(j: Job): string {
  return j.kind === "picked" ? JOBS[j.job]?.[0] ?? "" : SUGGESTIONS[j.index]?.[0] ?? "";
}

export function jobWhen(j: Job): string {
  return j.kind === "picked" ? (SCHEDULES[j.schedule] ?? "").replace(" at ", " · ") : SUGGESTIONS[j.index]?.[2] ?? "";
}

export function jobStatus(j: Job, g: ManagerModel): string {
  if (j.kind === "suggested") return "From the first report · not run yet";
  return g.report !== undefined ? "Next run tomorrow · 09:00" : "Starts after the first assessment";
}

export function taskSub(t: TaskModel): string {
  const when = t.state === "waiting" ? "needs approval" : t.state === "denied" ? "skipped: access denied" : ago(t.age);
  return `${t.boxName} · ${when}`;
}

export function activityText(a: ManagerModel["activity"][number]["what"], repo: string): string {
  switch (a.kind) {
    case "created": return "Manager created";
    case "cloned": return `Cloned the factory ${a.factory} · following FACTORY.md`;
    case "byAgent": return `Set up with ${agentName(a.agent)} during onboarding`;
    case "repoAdded": return "Repository added · first assessment started";
    case "reportReady": return "First report ready";
    case "answered": return `${a.approved ? "Approved" : "Denied"}: ${a.boxName} · ${accessVerb(a.access, repo)}`;
    case "jobAdded": return `Added job “${SUGGESTIONS[a.index]?.[0] ?? ""}”`;
    case "started": return `Started ${a.boxName}: ${a.title}`;
    case "finished": return `Finished ${a.boxName}: ${a.title}`;
  }
}

/** The manager's status pill, and whether it wants attention. */
export function managerStatus(g: ManagerModel): [string, boolean] {
  if (g.repo === undefined) return ["Idle", false];
  if (g.assessment?.waiting === true) return ["Waiting for you", true];
  if (g.assessment !== undefined) return ["Running first job", true];
  return ["Watching", false];
}

export function managerSubtitle(g: ManagerModel): string {
  const from = g.factory !== undefined ? ` · from ${g.factory}` : "";
  return g.repo !== undefined ? `Working on ${g.repo} · main${from}` : "No repository yet";
}
