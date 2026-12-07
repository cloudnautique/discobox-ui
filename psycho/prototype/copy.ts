// The prototype's words: option lists, the assessment's script, and how ages, expiries and
// access are said. The model (src/ui/psycho/prototype.rs) carries indices, ids and ages in
// seconds; everything a person reads is built here or in the views.
import type { Access, ApprovalModel, BoxItem, ConnectionsModel, Job, ManagerModel, TaskModel } from "../model";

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

/** What the agent offers, as `AGENT_FACTORIES` and `AGENT_REPOS` in prototype.rs. */
export const AGENT_FACTORIES = ["discobox-ai/factory-demo", "acme/factory"];
export const AGENT_REPOS = ["acme/web", "acme/terraform-provider-acme", "acme/docs"];

/** A line of the onboarding conversation. A `card` line is one the agent raises in Discobox
 * for the user to act on: the manager box to confirm, or an access request to answer. */
export type ChatLine =
  | { who: "you" | "agent"; text: string }
  | { who: "tool"; tool: string; text: string }
  | { who: "card"; card: "box" | "github" | "boxes"; text: string };

/** The onboarding conversation, line by line (`AGENT_LINES` in prototype.rs, which says where it
 * waits). The tools are the app's actions as the onboarding agent would call them; see
 * docs/design/onboarding/TODO.md. */
export function agentLines(m: { agent: number; factory?: number; repo?: number; job?: number; name: string; boxes: string; github: string }, computer: string): ChatLine[] {
  const agent = agentName(m.agent);
  const factory = AGENT_FACTORIES[m.factory ?? 0] ?? "";
  const repo = AGENT_REPOS[m.repo ?? 0] ?? "";
  const job = JOBS[m.job ?? 0]?.[0] ?? "";
  const priv = factory.startsWith("acme/");
  const answer = (n: string) => n === "ready" ? "approved" : n === "later" ? "denied" : "waiting for you";
  return [
    { who: "agent", text: `Hi. I’m ${agent}, running in a box on ${computer}. I’ll set up your first manager with you: a factory, a box for it to live in, the access it needs, and a first look at one of your repositories. I’ll explain each thing before I ask, and I can’t grant anything myself. You approve access in Discobox.` },
    { who: "tool", tool: "discobox · list_factories", text: `${AGENT_FACTORIES.length} factories · ${AGENT_FACTORIES.join(", ")}` },
    { who: "agent", text: "A factory is a repository of instructions for managers: what to ask you, how to look at a repo, which jobs it can run. The demo factory works on one repository and assesses it first. Which should I use?" },
    { who: "you", text: factory },
    { who: "tool", tool: "discobox · read_factory", text: `${factory} · FACTORY.md asks for a repository and a first job` },
    { who: "agent", text: "It needs two answers. First, which repository should the manager look after?" },
    { who: "you", text: repo },
    { who: "agent", text: `And once it has assessed ${repo}, what should it keep doing?` },
    { who: "you", text: job },
    { who: "agent", text: `The manager lives in a box of its own on ${computer}, called ${m.name}. It clones ${factory} there and keeps running after this conversation ends. Each job it runs gets a worker box under it. Shall I create it?` },
    { who: "you", text: `Create ${m.name}` },
    { who: "tool", tool: "discobox · create_box", text: `${m.name} · from ${factory} · cloning` },
    { who: "agent", text: `Now access. First GitHub, so ${m.name} can read ${repo}, push branches and open and review pull requests${priv ? `, and clone ${factory}, which is private` : ""}. The box never sees your token. It gets a stand-in that only works on those routes, for as long as you say, and its workers can borrow it.` },
    { who: "card", card: "github", text: `GitHub · push and review on ${repo} · ${answer(m.github)}` },
    { who: "agent", text: "Second, the Discobox API, so it can create, start and stop its own worker boxes. Workers start with no credentials and ask for what they need, the same way I just did." },
    { who: "card", card: "boxes", text: `Discobox API · its own worker boxes · ${answer(m.boxes)}` },
    { who: "agent", text: m.github === "later" ? `Noted. Without GitHub it can still read the code, but it skips pull requests and issues. Starting ${m.name} and its first assessment of ${repo}.` : `Thanks. Starting ${m.name} and its first assessment of ${repo}: it reads the code, CI, open issues and pull requests, and writes a report with jobs it suggests.` },
    { who: "tool", tool: "discobox · start_manager", text: `${m.name} · running · assessing ${repo}` },
    { who: "agent", text: `${m.name} is running. The assessment takes a few minutes and its report shows on ${m.name}’s page. I’m still here if you want to change anything, add a credential or set up another manager.` },
  ];
}

/** The choices the agent offers while it waits on the user. */
export function agentChoices(asking: string): [string, string][] {
  switch (asking) {
    case "factory": return FACTORIES.map(([repo, what]) => [repo, what]);
    case "repo": return AGENT_REPOS.map((r, i) => [r, i === 0 ? "Recently pushed" : "Seen on this computer"]);
    case "job": return JOBS.slice(0, 3).map(([title, what]) => [title, what]);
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
