// The prototype's words: option lists, the assessment's script, and how ages, expiries and
// access are said. The model (src/ui/psycho/prototype.rs) carries indices, ids and ages in
// seconds; everything a person reads is built here or in the views.
import type { Access, ApprovalModel, Job, ManagerModel, TaskModel } from "../model";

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
  return access === "readRepo" ? `Read code, pull requests and issues on ${repo}` : `Edit labels on ${repo}`;
}

/** The lower-case phrase, for sentences: `can edit labels on acme/web`. */
export function accessVerb(access: Access, repo: string): string {
  const t = accessText(access, repo);
  return t.charAt(0).toLowerCase() + t.slice(1);
}

export function accessRoute(access: Access, repo: string): string {
  return access === "readRepo" ? `GET  api.github.com/repos/${repo}/**` : `PATCH  api.github.com/repos/${repo}/labels/**`;
}

export function grantText(g: { duration: number; share: boolean }): string {
  return `${DURATIONS[g.duration] ?? ""}${g.share ? " · shared with workers" : ""}`;
}

export function approvalTitle(a: ApprovalModel, manager: string): string {
  return a.delegated ? `${a.boxName} wants GitHub access from ${manager}` : `${a.boxName} wants to use GitHub`;
}

/** The short form, for the sidebar. */
export function approvalShort(a: ApprovalModel): string {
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
  return g.repo !== undefined ? `Watching ${g.repo} · main · Claude` : "No repository yet · Claude";
}
