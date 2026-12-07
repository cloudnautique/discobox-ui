// Home (first run) and the manager setup walkthrough: Factory → its questions → Access → Review.
// A factory is a template repo that defines the manager; its box clones it and follows it. The
// empty-manager path skips the factory step.
import type { Child } from "@rune/ui";
import type { PrototypeModel, SetupModel } from "../model";
import { Btn, C, Card, Check, Dot, Hairline, Label, Link, P, Pill, Radio, T, Tile, VLine, go } from "./kit";
import { DURATIONS, FACTORIES, JOBS, RECENT, SCHEDULES, agentName, computerName, grantText, initials, managerStatus, managerSubtitle } from "./copy";

/** The repository it will work on, as `owner/repo · main`. */
function watches(s: SetupModel): string {
  return s.fromFactory ? `${s.repo ?? ""} · main` : "Nothing yet";
}

function factoryText(s: SetupModel): string {
  if (!s.fromFactory) return "None: an empty manager";
  const f = s.factory ?? "";
  if (!s.factoryPrivate) return `${f} · public`;
  return s.clone !== undefined ? `${f} · private, cloned with ${s.clone.credential}` : `${f} · private`;
}

function jobName(s: SetupModel): string {
  return JOBS[s.job]?.[0] ?? "";
}

function schedule(s: SetupModel): string {
  return (SCHEDULES[s.schedule] ?? "").toLowerCase();
}

/** What setup has chosen for GitHub, in a line. */
function credentialsText(s: SetupModel): string {
  if (s.github === "ready" && s.grant !== undefined) return `${s.grant.credential}, push and review on this repo only, ${DURATIONS[s.grant.duration] ?? ""}${s.grant.share ? " · shared with workers" : ""}`;
  if (s.github === "later") return "None yet. It asks when a job needs access.";
  return "";
}

// ── Home ────────────────────────────────────────────────────────────────────────────────────

export function Home({ m }: { m: PrototypeModel }) {
  if (m.managers.length > 0) {
    return (
      <col grow={1} h="full" fill={C.canvas} center>
        <col w={640} gap={20}>
          <row gap={12} align="end" w="full">
            <col gap={6} grow={1}>
              <Label>{`Connected to ${computerName(m)}`}</Label>
              <text {...T.display}>Welcome back</text>
            </col>
            <Btn k="home-agent" small kind="ghost" onPress={go(m.agent !== undefined ? { op: "startAgent" } : { op: "beginHarness" })}>
              {m.agent !== undefined ? `Ask ${agentName(m.agent.agent)}` : "Set up with an agent"}
            </Btn>
            <Btn k="home-new-manager" small onPress={go({ op: "begin", fromFactory: true })}>New manager</Btn>
          </row>
          <Card gap={0} pad={0}>
            {m.managers.map((g, i) => {
              const [status, attention] = managerStatus(g);
              return (
                <col w="full">
                  {i > 0 && <Hairline />}
                  <row key={`home-manager-${i}`} w="full" px={16} py={12} gap={12} align="center">
                    <Tile dark size={36}>{initials(g.name)}</Tile>
                    <col gap={2} grow={1} minW={0}>
                      <text {...T.headline}>{g.name}</text>
                      <text {...T.caption}>{managerSubtitle(g)}</text>
                    </col>
                    <Pill accent={attention}>{status}</Pill>
                    <Btn k={`home-open-manager-${i}`} kind={i === m.current ? "primary" : "secondary"} small
                      onPress={go({ op: "openManager", index: i })}>Open</Btn>
                  </row>
                </col>
              );
            })}
          </Card>
          {m.approvals.length > 0 && (
            <Card accent pad={14} gap={6}>
              <row gap={10} align="center">
                <Dot color={C.accent} />
                <text {...T.headline} grow={1}>{`${m.approvals.length} ${m.approvals.length === 1 ? "request needs" : "requests need"} you`}</text>
                <Btn k="home-inbox" small onPress={go({ op: "nav", screen: "inbox" })}>Open inbox</Btn>
              </row>
            </Card>
          )}
          <P>Each manager runs in a box of its own, and its workers in boxes under it. “Start over” in the sidebar removes them and begins again from the first run.</P>
        </col>
      </col>
    );
  }
  return (
    <col grow={1} h="full" fill={C.canvas} center>
      <col w={760} gap={24}>
        <col gap={6}>
          <Label>{`Connected to ${computerName(m)}`}</Label>
          <text {...T.display}>Set up your first manager</text>
          <P style={T.bodySecondary}>A manager is a box that keeps running. It follows a factory’s instructions, works on a repository, runs its jobs in worker boxes, and reports back. An agent can walk you through it, or you can fill in the forms.</P>
        </col>
        <row gap={12} align="stretch">
          <Card grow={1} accent>
            <Tile accent>A</Tile>
            <text {...T.headline}>Set up with an agent</text>
            <P>Choose Claude Code, Codex or another agent and sign it in. It walks you through the factory, the manager and its access, and asks before anything is granted.</P>
            <box grow={1} />
            <Btn k="begin-agent" kind="primary" onPress={go({ op: "beginHarness" })}>Choose an agent</Btn>
          </Card>
          <Card grow={1}>
            <Tile>F</Tile>
            <text {...T.headline}>Fill in the forms</text>
            <P>Pick a factory, answer its questions and grant access yourself, step by step.</P>
            <box grow={1} />
            <Btn k="begin-factory" onPress={go({ op: "begin", fromFactory: true })}>Choose a factory</Btn>
          </Card>
          <Card grow={1}>
            <Tile>+</Tile>
            <text {...T.headline}>Start without a repo</text>
            <P>Create the manager now and add a repo later.</P>
            <box grow={1} />
            <Btn k="begin-empty" onPress={go({ op: "begin", fromFactory: false })}>Create empty manager</Btn>
          </Card>
        </row>
      </col>
    </col>
  );
}

// ── Setup walkthrough ───────────────────────────────────────────────────────────────────────

const STEPS = ["Factory", "Its questions", "Access", "Review & start"];

function Stepper({ s, name }: { s: SetupModel; name: string }) {
  const access = [s.boxes ? "Discobox API" : "", s.github === "ready" ? "GitHub" : s.github === "later" ? "GitHub when it asks" : ""]
    .filter((x) => x !== "").join(", ");
  const done = [
    s.fromFactory ? s.factory ?? "" : "Skipped",
    s.fromFactory ? `${s.repo ?? ""} · ${jobName(s).toLowerCase()}` : "One-off jobs",
    access,
    "",
  ];
  return (
    <col w={248} h="full" fill={C.sidebar} px={16} pt={20} pb={16} gap={20}>
      <col gap={4}>
        <Label>New manager</Label>
        <text {...T.title} noWrap truncate>{name}</text>
      </col>
      <col gap={4}>
        {STEPS.map((title, i) => {
          const skipped = i === 0 && !s.fromFactory;
          const isDone = i < s.step && !skipped;
          const current = i === s.step;
          const label = i === 1 && !s.fromFactory ? "Jobs" : title;
          return (
            <row px={8} py={8} gap={10} align="start" radius={8} fill={current ? C.window : C.sidebar} border={current ? C.line : C.sidebar} borderWidth={1}>
              <row w={20} h={20} radius={10} center fill={isDone ? C.ink : current ? C.accent : C.window}
                border={isDone ? C.ink : current ? C.accent : C.lineStrong} borderWidth={1}>
                <text size={10} weight={700} color={isDone || current ? C.inverse : C.ink3}>{isDone ? "✓" : skipped ? "–" : String(i + 1)}</text>
              </row>
              <col gap={2} grow={1} minW={0}>
                <text size={13} weight={current ? 600 : 500} color={isDone || current ? C.ink : C.ink3}>{label}</text>
                {(isDone || skipped) && (done[i] ?? "") !== "" && <text {...T.caption} noWrap truncate>{done[i] ?? ""}</text>}
              </col>
            </row>
          );
        })}
      </col>
      <box grow={1} />
      <Card pad={12} gap={6}>
        <text {...T.headline}>New to credentials?</text>
        <P>Boxes never see your real tokens. See how access is granted and taken back.</P>
        <Link k="setup-explain" onPress={go({ op: "explain" })}>How credentials work →</Link>
      </Card>
    </col>
  );
}

function Summary({ s, name }: { s: SetupModel; name: string }) {
  const access = [s.boxes ? "Discobox API: its own worker boxes" : "", credentialsText(s)].filter((x) => x !== "").join("\n");
  const rows: [string, string][] = [
    ["Factory", s.fromFactory && s.factory === undefined ? "" : factoryText(s)],
    ["Works on", s.step < 1 || (s.fromFactory && s.repo === undefined) ? "" : watches(s)],
    ["Jobs", s.step < 2 ? "" : s.fromFactory ? `1. Assess the repo (runs once, now)\n2. ${jobName(s)} · ${schedule(s)}` : "One-off jobs until it has a repo"],
    ["Access", s.step < 3 ? "" : access],
  ];
  return (
    <col w={290} h="full" fill={C.canvas} px={20} pt={24} gap={16}>
      <text {...T.headline}>Your manager</text>
      <Card gap={14}>
        <row gap={10} align="center">
          <Tile dark>{initials(name)}</Tile>
          <col gap={2} grow={1} minW={0}>
            <text {...T.headline} noWrap truncate>{name}</text>
            <text {...T.caption}>Claude · Automatic placement</text>
          </col>
        </row>
        <Hairline />
        {rows.map(([label, value]) => (
          <col gap={3} w="full">
            <Label>{label}</Label>
            {value !== "" ? <P style={T.callout}>{value}</P> : <text {...T.callout} color={C.ink3}>Not set yet</text>}
          </col>
        ))}
      </Card>
      {s.fromFactory && (
        <Card pad={12} gap={6} accent>
          <text {...T.headline} color={C.accent}>First thing it does</text>
          <P>Clones the factory into its box and follows FACTORY.md. The factory’s first job reads the repo and reports back.</P>
        </Card>
      )}
    </col>
  );
}

function Section(p: { title: string; help?: string; children?: Child }) {
  return (
    <col gap={8} w="full">
      <col gap={2} w="full">
        <text {...T.headline}>{p.title}</text>
        {p.help !== undefined && <P>{p.help}</P>}
      </col>
      {p.children}
    </col>
  );
}

function Choice(p: { k: string; on: boolean; title: string; body: string; tag?: string; mono?: boolean; onPress: () => void }) {
  return (
    <row key={p.k} w="full" pad={14} gap={12} align="start" radius={10} fill={p.on ? C.accentSoft : C.window}
      border={p.on ? C.accentLine : C.line} borderWidth={1} role="radio" label={p.title} selected={p.on}
      cursor="pointer" focusable hover={p.on ? C.accentSoft : C.canvas} onPress={p.onPress}>
      <Radio on={p.on} />
      <col gap={3} grow={1} minW={0}>
        <row gap={8} align="center"><text {...(p.mono === true ? T.mono : T.headline)} color={C.ink}>{p.title}</text>{p.tag !== undefined && <Pill>{p.tag}</Pill>}</row>
        <P>{p.body}</P>
      </col>
    </row>
  );
}

function Chips(p: { k: string; items: string[] }) {
  return (
    <row gap={8} wrap>
      {p.items.map((r, i) => (
        <row key={`${p.k}-${i}`} h={22} px={9} center radius={11} fill={C.window} border={C.line} borderWidth={1}
          cursor="pointer" hover={C.hover} role="button" label={r} onPress={go({ op: "pickRecent", repo: r })}>
          <text size={11} color={C.ink2}>{r}</text>
        </row>
      ))}
    </row>
  );
}

function FactoryStep({ s }: { s: SetupModel }) {
  const f = s.factory;
  const status = !s.factoryTyped ? "Pick one, or enter your own:"
    : f === undefined ? "Use owner/repository or a GitHub URL"
      : s.factoryPrivate ? `Found · ${f} · private` : `Found · ${f} · public`;
  return (
    <col gap={20} w="full">
      <Section title="Factory repo" help="It holds FACTORY.md: the manager’s standing instructions, the questions it asks before it starts, and the jobs it can run.">
        <col gap={8} w="full">
          {FACTORIES.map(([repo, body, tag], i) => (
            <Choice k={`factory-${i}`} on={f === repo} title={repo} body={body} tag={tag} mono onPress={go({ op: "pickFactory", repo })} />
          ))}
        </col>
        <protoField field="factory" placeholder="owner/factory-repo or Git URL" />
        <row gap={8} align="center" h={20}>
          {s.factoryTyped && <Dot color={f !== undefined ? C.ink : C.ink3} size={6} />}
          <text {...T.caption} color={f !== undefined ? C.ink : C.ink2}>{status}</text>
        </row>
      </Section>
      {s.factoryPrivate && f !== undefined && (
        <col w="full" radius={12} border={s.clone !== undefined ? C.line : C.accentLine} borderWidth={1}>
          <Need tile="GH" name={`Clone ${f}`} state={s.clone !== undefined ? "ready" : "missing"} scope={`GET  github.com/${f}.git/**`}
            why="This factory is private. Discobox needs read access to clone it into the manager’s box. Only this repo, read-only."
            {...(s.clone !== undefined ? { note: `${s.clone.credential} · ${DURATIONS[s.clone.duration] ?? ""}` } : {})}
            action={s.clone !== undefined
              ? <Btn k="clone-change" small onPress={go({ op: "addCloneCredential" })}>Change…</Btn>
              : <Btn k="clone-add" small kind="primary" onPress={go({ op: "addCloneCredential" })}>Add…</Btn>} />
        </col>
      )}
      <Card pad={14} gap={6} fill={C.canvas}>
        <text {...T.headline}>Which repo does it work on?</text>
        <P>The factory asks, next. A factory can be reused: each manager made from it answers its questions with a repo of its own.</P>
      </Card>
    </col>
  );
}

function QuestionsStep({ s }: { s: SetupModel }) {
  if (!s.fromFactory) {
    return (
      <col gap={16} w="full">
        <Card pad={14} gap={6} fill={C.canvas}>
          <text {...T.headline}>No repository, so no recurring jobs yet</text>
          <P>Without a repo the manager takes one-off jobs you give it from its page. When you add a repo, it assesses it first and then you can pick a recurring job.</P>
        </Card>
      </col>
    );
  }
  return (
    <col gap={20} w="full">
      <row gap={8} align="center"><Label>From FACTORY.md</Label><text {...T.mono} color={C.ink2}>{s.factory ?? ""}</text></row>
      <Section title="Which repository should it work on?" help="A GitHub URL or owner/repository. It clones this beside the factory.">
        <protoField field="repo" placeholder="owner/repository or Git URL" />
        <row gap={8} align="center" h={20}>
          {s.repoTyped && <Dot color={s.repo !== undefined ? C.ink : C.ink3} size={6} />}
          <text {...T.caption} color={s.repo !== undefined ? C.ink : C.ink2}>
            {!s.repoTyped ? "Try one of these:" : s.repo !== undefined ? `Found · ${s.repo}` : "Use owner/repository or a GitHub URL"}
          </text>
        </row>
        <Chips k="recent" items={RECENT} />
      </Section>
      <Card pad={14} gap={8} fill={C.canvas}>
        <row gap={8} align="center">
          <Check on />
          <text {...T.headline} grow={1}>First: assess the repo</text>
          <Pill>The factory’s first job</Pill>
        </row>
        <P>Open PRs and who they wait on, open issues by label, how labels are used, and what has gone stale. You get a report when it is done.</P>
      </Card>
      <Section title="Then, which job should it repeat?">
        <col gap={8} w="full">
          {JOBS.map(([title, body, tag], i) => (
            <Choice k={`job-${i}`} on={s.job === i} title={title} body={body} {...(tag !== undefined ? { tag } : {})} onPress={go({ op: "pickJob", index: i })} />
          ))}
        </col>
      </Section>
      <Section title="When">
        <segmented name="proto-schedule" options={SCHEDULES} selected={s.schedule}
          onPick={({ index }) => go({ op: "pickSchedule", index })()} />
      </Section>
      <Section title="Name" help="Shown in the sidebar and in approval requests. Leave it empty to use the suggestion.">
        <protoField field="name" placeholder={s.name} />
      </Section>
    </col>
  );
}

function Need(p: { tile: string; name: string; state: string; why: string; scope: string; note?: string; action?: Child }) {
  const badge = p.state === "ready" ? <row gap={6} align="center"><Dot color={C.ink} size={7} /><text {...T.caption} color={C.ink}>Ready</text></row>
    : p.state === "missing" ? <row gap={6} align="center"><Dot color={C.accent} size={7} /><text {...T.caption} color={C.accent}>Needed</text></row>
      : p.state === "later" ? <row gap={6} align="center"><Dot ring size={7} /><text {...T.caption}>It will ask</text></row>
        : p.state === "optional" ? <row gap={6} align="center"><Dot ring size={7} /><text {...T.caption}>Optional</text></row>
          : <row gap={6} align="center"><Dot ring size={7} /><text {...T.caption}>Managed in Settings</text></row>;
  return (
    <row w="full" px={14} py={12} gap={12} align="center">
      <Tile>{p.tile}</Tile>
      <col gap={2} grow={1} minW={0}>
        <row gap={8} align="center"><text {...T.headline}>{p.name}</text>{badge}</row>
        <P>{p.why}</P>
        <text {...T.mono} color={C.ink2} noWrap truncate>{p.scope}</text>
        {p.note !== undefined && <text {...T.caption} color={C.ink}>{p.note}</text>}
      </col>
      {p.action}
    </row>
  );
}

function AccessStep({ s, computer }: { s: SetupModel; computer: string }) {
  const repo = s.repo ?? "owner/repo";
  return (
    <col gap={20} w="full">
      <col w="full" radius={12} border={C.line} borderWidth={1}>
        <Need tile="DB" name="Discobox API" state={s.boxes ? "ready" : "missing"} scope={`${computer} · /agent/sandboxes/** · only boxes it creates`}
          why={`Lets ${s.name} manage itself: create, start and stop its worker boxes, and read their terminals. It can’t touch boxes it didn’t create.`}
          action={s.boxes
            ? <Btn k="cred-boxes-undo" small kind="ghost" onPress={go({ op: "allowBoxes" })}>Undo</Btn>
            : <Btn k="cred-boxes-allow" small kind="primary" onPress={go({ op: "allowBoxes" })}>Allow</Btn>} />
        <Hairline />
        <Need tile="GH" name={s.fromFactory ? `GitHub · ${repo}` : "GitHub"} state={s.github} scope={`GET, POST, PATCH, PUT  api.github.com/repos/${repo}/**`}
          why={s.fromFactory ? "Push branches and open pull requests, and review and approve them. Its workers use it, shared, to do the work." : "Only once it has a repo. You can add it now or later."}
          {...(s.grant !== undefined ? { note: `${s.grant.credential} · ${grantText(s.grant)}` } : {})}
          action={s.github === "ready"
            ? <Btn k="cred-github-change" small onPress={go({ op: "addCredential" })}>Change…</Btn>
            : <Btn k="cred-github-add" small kind={s.boxes ? "primary" : "secondary"} onPress={go({ op: "addCredential" })}>Add…</Btn>} />
        {s.clone !== undefined && s.factory !== undefined && <Hairline />}
        {s.clone !== undefined && s.factory !== undefined && (
          <Need tile="GH" name={`Clone ${s.factory}`} state="ready" scope={`GET  github.com/${s.factory}.git/**`}
            why="Added with the factory. Only Discobox uses it, to clone the factory into the box." note={`${s.clone.credential} · ${DURATIONS[s.clone.duration] ?? ""}`} />
        )}
        <Hairline />
        <Need tile="C" name="Claude sign-in" state="settings" scope="Settings → Harnesses → Claude"
          why="The agent’s own sign-in. Managed per harness, not per box." />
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
        <Link k="cred-explain" onPress={go({ op: "explain" })}>How credentials work →</Link>
      </Card>
    </col>
  );
}

function ReviewStep({ s }: { s: SetupModel }) {
  const credentials = credentialsText(s);
  const rows: [string, string, string?][] = [
    ["Factory", factoryText(s), s.fromFactory ? "Its box clones the factory and follows FACTORY.md." : undefined],
    ["Works on", s.fromFactory ? watches(s) : "None yet: add one later"],
    s.fromFactory
      ? ["Jobs", "Assess the repo, now", `Then: ${jobName(s)}, ${schedule(s)}`]
      : ["Jobs", "None yet", "Give it one-off jobs from its page."],
    ["Agent", "Claude · Automatic placement", "Stays running while it has jobs"],
    ["Discobox API", s.boxes ? "Its own worker boxes" : "Not allowed", "Create, start and stop them. Nothing else in the project."],
    ["GitHub", credentials !== "" ? credentials : "None", "Anything else, it asks you first."],
  ];
  return (
    <col gap={16} w="full">
      <col w="full" radius={12} border={C.line} borderWidth={1}>
        {rows.map(([label, value, detail], i) => (
          <col w="full">
            {i > 0 && <Hairline />}
            <row w="full" px={14} py={12} gap={16} align="start">
              <text {...T.calloutSecondary} w={110}>{label}</text>
              <col gap={2} grow={1} minW={0}>
                <P style={T.callout}>{value}</P>
                {detail !== undefined && <P>{detail}</P>}
              </col>
            </row>
          </col>
        ))}
      </col>
    </col>
  );
}

export function Setup({ m }: { m: PrototypeModel }) {
  const s = m.setup;
  if (s === undefined) return <col grow={1} />;
  const titles = [
    "Which factory should it start from?",
    s.fromFactory ? "The factory’s questions" : "What should it do?",
    "Give it access",
    "Ready to start",
  ];
  const leads = [
    "A factory is a repo that defines a manager. The manager’s box clones it as its own source and starts working from its instructions.",
    s.fromFactory
      ? `${s.factory ?? "The factory"} asks these before it starts: which repo to work on, and what to do there.`
      : "It starts without a repository.",
    s.fromFactory
      ? "Two things let it work: the Discobox API, to run its own worker boxes, and GitHub, to push and review on the repo. Grant GitHub now, or approve it when the manager asks."
      : "The Discobox API lets it run its own worker boxes. GitHub can wait until it has a repo.",
    s.fromFactory
      ? "Discobox creates the box, clones the factory and starts it. The factory’s first job assesses the repo. The manager keeps running until you stop it."
      : "Discobox creates the box. Add a repository from its page when you’re ready.",
  ];
  const first = s.fromFactory ? 0 : 1;
  const next = s.step === 3
    ? <Btn k="setup-start" kind="primary" onPress={go({ op: "startManager" })}>Start manager</Btn>
    : <Btn k="setup-next" kind="primary" disabled={!s.canContinue} onPress={go({ op: "next" })}>Continue</Btn>;
  return (
    <row grow={1} h="full" minW={0}>
      <Stepper s={s} name={s.name} />
      <VLine />
      <col grow={1} minW={0} h="full" fill={C.window}>
        <col grow={1} minH={0} px={40} pt={32} pb={24} gap={22} scrollY>
          <col gap={6} maxW={640} w="full">
            <text {...T.caption}>{`Step ${s.step + 1} of 4`}</text>
            <text {...T.display}>{titles[s.step] ?? ""}</text>
            <P style={T.bodySecondary}>{leads[s.step] ?? ""}</P>
          </col>
          <col maxW={640} w="full">
            {s.step === 0 ? <FactoryStep s={s} /> : s.step === 1 ? <QuestionsStep s={s} /> : s.step === 2 ? <AccessStep s={s} computer={computerName(m)} /> : <ReviewStep s={s} />}
          </col>
        </col>
        <Hairline />
        <row h={60} px={40} gap={10} align="center">
          {s.step > first
            ? <Btn k="setup-back" onPress={go({ op: "back" })}>Back</Btn>
            : <Btn k="setup-cancel" kind="ghost" onPress={go({ op: "cancelSetup" })}>Cancel</Btn>}
          <box grow={1} />
          {s.step === 0 && <Btn k="setup-skip" kind="ghost" onPress={go({ op: "skipRepo" })}>Skip: start an empty manager</Btn>}
          {s.step === 2 && s.github === "missing" && <Btn k="setup-later" kind="ghost" disabled={!s.boxes} onPress={go({ op: "decideLater" })}>Decide GitHub when it asks</Btn>}
          {next}
        </row>
      </col>
      <VLine />
      <Summary s={s} name={s.name} />
    </row>
  );
}
