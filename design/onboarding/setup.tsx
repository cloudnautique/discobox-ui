// The manager setup walkthrough: Repository → Job → Credentials → Review & start.
import type { Child } from "@rune/ui";
import { Btn, C, Card, Check, Dot, Field, Hairline, Label, LinkText, P, Pill, Radio, Select, T, Tile, VLine, Window } from "./kit";

type Step = 0 | 1 | 2 | 3;
const STEPS = ["Repository", "Job", "Credentials", "Review & start"];

/** What each step shows in the stepper once it is done. */
const DONE = ["acme/terraform-provider-acme", "Assess, then triage daily", "GitHub · 1 more optional", ""];

function Stepper(p: { at: Step }) {
  return (
    <col w={248} h="full" fill={C.sidebar} px={16} pt={20} pb={16} gap={20}>
      <col gap={4}>
        <Label>New manager</Label>
        <text {...T.title}>terraform-manager</text>
      </col>
      <col gap={4}>
        {STEPS.map((title, i) => {
          const done = i < p.at;
          const current = i === p.at;
          return (
            <row px={8} py={8} gap={10} align="start" radius={8} fill={current ? C.window : C.sidebar}
              border={current ? C.line : C.sidebar} borderWidth={1}>
              <row w={20} h={20} radius={10} center fill={done ? C.ink : current ? C.accent : C.window}
                border={done ? C.ink : current ? C.accent : C.lineStrong} borderWidth={1}>
                <text size={10} weight={700} color={done || current ? C.inverse : C.ink3}>{done ? "✓" : String(i + 1)}</text>
              </row>
              <col gap={2} grow={1} minW={0}>
                <text size={13} weight={current ? 600 : 500} color={done || current ? C.ink : C.ink3}>{title}</text>
                {done && DONE[i] !== "" && <text {...T.caption} noWrap truncate>{DONE[i] ?? ""}</text>}
              </col>
            </row>
          );
        })}
      </col>
      <box grow={1} />
      <Card pad={12} gap={6} fill={C.window}>
        <text {...T.headline}>New to credentials?</text>
        <P>Boxes never see your real tokens. See how access is granted and taken back.</P>
        <LinkText>How credentials work →</LinkText>
      </Card>
    </col>
  );
}

/** The summary that fills in as you go (borrowed from Claude Projects' right-hand panel). */
function Summary(p: { at: Step }) {
  const row = (label: string, value: string, filled: boolean) => (
    <col gap={3}>
      <Label>{label}</Label>
      {filled ? <text {...T.callout}>{value}</text> : <text {...T.callout} color={C.ink3}>Not set yet</text>}
    </col>
  );
  return (
    <col w={300} h="full" fill={C.canvas} px={20} pt={24} gap={16}>
      <text {...T.headline}>Your manager</text>
      <Card gap={14}>
        <row gap={10} align="center">
          <Tile dark>tm</Tile>
          <col gap={2} grow={1}>
            <text {...T.headline}>terraform-manager</text>
            <text {...T.caption}>Claude · Automatic placement</text>
          </col>
        </row>
        <Hairline />
        {row("Watches", "acme/terraform-provider-acme · main", p.at >= 1)}
        {row("Jobs", "1. Assess the repo (runs once, now)\n2. Triage new issues · daily 09:00", p.at >= 2)}
        {row("Credentials", "GitHub · this repo · shared with workers", p.at >= 3)}
      </Card>
      <Card pad={12} gap={6} accent>
        <text {...T.headline} color={C.accent}>First thing it does</text>
        <P>Reads the repo and reports back: open PRs, open issues, how labels are used, and what is going stale.</P>
      </Card>
    </col>
  );
}

function Wizard(p: { at: Step; title: string; lead: string; children?: Child; next: string; nextKind?: "primary" | "disabled"; skip?: string }) {
  return (
    <Window title="New manager">
      <Stepper at={p.at} />
      <VLine />
      <col grow={1} minW={0} h="full" fill={C.window}>
        <col grow={1} minH={0} px={48} pt={36} gap={24} scrollY>
          <col gap={6} maxW={620}>
            <text {...T.caption}>{`Step ${p.at + 1} of 4`}</text>
            <text {...T.display}>{p.title}</text>
            <P style={T.bodySecondary}>{p.lead}</P>
          </col>
          <col gap={20} maxW={620} w="full">{p.children}</col>
        </col>
        <Hairline />
        <row h={60} px={48} gap={10} align="center">
          {p.at > 0 ? <Btn>Back</Btn> : <Btn kind="ghost">Cancel</Btn>}
          <box grow={1} />
          {p.skip !== undefined && <Btn kind="ghost">{p.skip}</Btn>}
          <Btn kind={p.nextKind ?? "primary"}>{p.next}</Btn>
        </row>
      </col>
      <VLine />
      <Summary at={p.at} />
    </Window>
  );
}

function Section(p: { title: string; help?: string; children?: Child; trailing?: Child }) {
  return (
    <col gap={8} w="full">
      <row gap={8} align="end">
        <col gap={2} grow={1} minW={0}>
          <text {...T.headline}>{p.title}</text>
          {p.help !== undefined && <P>{p.help}</P>}
        </col>
        {p.trailing}
      </row>
      {p.children}
    </col>
  );
}

// ── Step 1: repository ──────────────────────────────────────────────────────────────────────

export function setupRepo() {
  return (
    <Wizard at={0} title="Which repository should it watch?"
      lead="The manager clones this repository, keeps it up to date, and runs its jobs against it. You can change it later."
      next="Continue" skip="Skip, add a repo later">
      <Section title="Repository" help="A GitHub URL or owner/repository.">
        <Field value="acme/terraform-provider-acme" focused trailing="Found · public · Go" />
        <row gap={8} align="center">
          <text {...T.caption}>Recent:</text>
          <Pill outline>acme/infra-live</Pill>
          <Pill outline>acme/terraform-provider-acme</Pill>
          <Pill outline>acme/docs</Pill>
        </row>
      </Section>
      <Section title="Branch to watch">
        <Select value="main (default branch)" w={280} />
      </Section>
      <Card pad={14} gap={6} fill={C.canvas}>
        <text {...T.headline}>A folder on this computer?</text>
        <P>Not yet. A manager starts from a remote Git URL for now. Push your checkout to GitHub first, or start without a repo and add one later.</P>
      </Card>
      <Section title="Name" help="Shown in the sidebar and in approval requests.">
        <Field value="terraform-manager" w={320} />
      </Section>
    </Wizard>
  );
}

// ── Step 2: job ─────────────────────────────────────────────────────────────────────────────

function JobOption(p: { on: boolean; title: string; body: string; tag?: string }) {
  return (
    <row w="full" pad={14} gap={12} align="start" radius={10} fill={p.on ? C.accentSoft : C.window}
      border={p.on ? C.accentLine : C.line} borderWidth={1}>
      <Radio on={p.on} />
      <col gap={3} grow={1} minW={0}>
        <row gap={8} align="center">
          <text {...T.headline}>{p.title}</text>
          {p.tag !== undefined && <Pill>{p.tag}</Pill>}
        </row>
        <P>{p.body}</P>
      </col>
    </row>
  );
}

export function setupJob() {
  return (
    <Wizard at={1} title="What should it do?"
      lead="Every manager starts by assessing the repo. Then pick the job it repeats. You can add more jobs, or change this one, at any time."
      next="Continue">
      <Card pad={14} gap={8} fill={C.canvas}>
        <row gap={8} align="center">
          <Check on />
          <text {...T.headline} grow={1}>First: assess the repo</text>
          <Pill>Runs once, right away</Pill>
        </row>
        <P>Open PRs and who they wait on, open issues by label, how labels are used, and what has gone stale. You get a report when it is done.</P>
      </Card>
      <Section title="Then, on a schedule">
        <col gap={8} w="full">
          <JobOption on title="Triage new issues" tag="Suggested"
            body="Labels new issues, asks for missing details, and flags duplicates. Never closes anything without asking." />
          <JobOption on={false} title="Keep pull requests moving"
            body="Nudges reviewers on PRs waiting more than a few days and rebases its own branches." />
          <JobOption on={false} title="Watch CI on main"
            body="When main goes red, finds the change that broke it and opens an issue." />
          <JobOption on={false} title="Write my own"
            body="Describe the job in your own words. It becomes the manager's standing prompt." />
        </col>
      </Section>
      <row gap={16} w="full">
        <col gap={6} grow={1}><text {...T.headline}>When</text><Select value="Every day at 09:00" /></col>
        <col gap={6} grow={1}><text {...T.headline}>Agent</text><Select value="Claude (default harness)" /></col>
      </row>
    </Wizard>
  );
}

// ── Step 3: credentials ─────────────────────────────────────────────────────────────────────

function Need(p: { tile: string; name: string; why: string; scope: string; state: "ready" | "missing" | "optional" | "separate"; action: string }) {
  const state = p.state === "ready"
    ? <row gap={6} align="center"><Dot color={C.ink} size={7} /><text {...T.caption} color={C.ink}>Ready</text></row>
    : p.state === "missing"
      ? <row gap={6} align="center"><Dot color={C.accent} size={7} /><text {...T.caption} color={C.accent}>Needed</text></row>
      : p.state === "optional"
        ? <row gap={6} align="center"><Dot ring size={7} /><text {...T.caption}>Optional</text></row>
        : <row gap={6} align="center"><Dot ring size={7} /><text {...T.caption}>Managed in Settings</text></row>;
  return (
    <row w="full" px={14} py={12} gap={12} align="center">
      <Tile>{p.tile}</Tile>
      <col gap={2} grow={1} minW={0}>
        <row gap={8} align="center"><text {...T.headline}>{p.name}</text>{state}</row>
        <P>{p.why}</P>
        <text {...T.mono} color={C.ink2} noWrap truncate>{p.scope}</text>
      </col>
      <Btn small kind={p.state === "missing" ? "primary" : "secondary"}>{p.action}</Btn>
    </row>
  );
}

export function setupCredentials() {
  return (
    <Wizard at={2} title="Give it access"
      lead="The manager asks for what its jobs need. Grant it now, or leave it and approve each request when the manager asks."
      next="Continue" skip="Decide when it asks">
      <col w="full" radius={12} border={C.line} borderWidth={1}>
        <Need tile="GH" name="GitHub" state="missing" action="Add…"
          why="Read pull requests, issues and labels. The triage job also needs to add labels and comments."
          scope="GET, POST, PATCH  api.github.com/repos/acme/terraform-provider-acme/**" />
        <Hairline />
        <Need tile="C" name="Claude sign-in" state="ready" action="Settings…"
          why="The agent's own sign-in. Managed per harness, not per box."
          scope="Settings → Harnesses → Claude" />
        <Hairline />
        <Need tile="TF" name="Terraform registry" state="optional" action="Add…"
          why="Only if a job should read private modules. Skip this for now."
          scope="GET  registry.terraform.io/**" />
      </col>
      <Card pad={14} gap={10} fill={C.canvas}>
        <text {...T.headline}>What happens when you add one</text>
        <row gap={20} align="start" w="full">
          {[
            ["1", "You paste a token, or pick one you saved before."],
            ["2", "It stays on your Discobox computer. The box gets a stand-in."],
            ["3", "The real token is swapped in only for the hosts and paths listed above."],
          ].map(([n, body]) => (
            <col gap={6} grow={1} w={1} minW={0}>
              <Tile size={20}>{n ?? ""}</Tile>
              <P>{body ?? ""}</P>
            </col>
          ))}
        </row>
        <LinkText>How credentials work →</LinkText>
      </Card>
    </Wizard>
  );
}

// ── Step 4: review ──────────────────────────────────────────────────────────────────────────

function ReviewRow(p: { label: string; value: string; detail?: string }) {
  return (
    <row w="full" px={14} py={12} gap={16} align="start">
      <text {...T.calloutSecondary} w={120}>{p.label}</text>
      <col gap={2} grow={1} minW={0}>
        <text {...T.callout}>{p.value}</text>
        {p.detail !== undefined && <P>{p.detail}</P>}
      </col>
      <LinkText>Edit</LinkText>
    </row>
  );
}

export function setupReview() {
  return (
    <Wizard at={3} title="Ready to start"
      lead="Discobox creates the box, clones the repo and starts the first job. The manager keeps running until you stop it."
      next="Start manager">
      <col w="full" radius={12} border={C.line} borderWidth={1}>
        <ReviewRow label="Repository" value="acme/terraform-provider-acme · main" />
        <Hairline />
        <ReviewRow label="Jobs" value="Assess the repo, now" detail="Then: Triage new issues, every day at 09:00" />
        <Hairline />
        <ReviewRow label="Agent" value="Claude · Automatic placement" detail="2 vCPU · 4 GB · stays awake while jobs run" />
        <Hairline />
        <ReviewRow label="Credentials" value="GitHub, for this repo only, for 30 days"
          detail="It may pass read-only GitHub access to boxes it starts. Anything else, it asks you first." />
        <Hairline />
        <ReviewRow label="Discobox API" value="On" detail="Lets the manager start and stop its own worker boxes." />
      </col>
      <row gap={8} align="center">
        <Check on />
        <text {...T.callout}>Notify me when the first report is ready</text>
      </row>
    </Wizard>
  );
}
