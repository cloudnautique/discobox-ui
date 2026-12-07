// Onboarding, step 2: the agent from step 1 (harness.tsx) drives the rest. Its conversation, as a
// chat or as its terminal, on the left; what it has set up so far on the right. It explains each
// thing before it asks, calls the app's actions as tools, and raises cards for the user to act on:
// the manager box to confirm, and access requests to approve. Those cards, and "Details…" on them
// (the approval sheet), are the only forms left. The agent isn't real: the conversation is
// `agentLines` in copy.ts, played on the prototype's clock, and its requests are real prototype
// approvals.
import type { AgentModel, ApprovalModel, PrototypeModel } from "../model";
import { Btn, C, Dot, Hairline, Label, Link, P, Pill, T, Tile, VLine, go } from "./kit";
import type { ChatLine } from "./copy";
import { AGENTS, AGENT_FACTORIES, AGENT_REPOS, JOBS, STEPS, accessRoute, accessText, agentChoices, agentLines, agentName, computerName, grantText } from "./copy";

const CARD_IDS = { github: "agent-github", boxes: "agent-boxes" } as const;

function pending(m: PrototypeModel, card: "github" | "boxes"): ApprovalModel | undefined {
  return m.approvals.find((a) => a.id === CARD_IDS[card]);
}

/** An access request the agent raised, answered here. "Details…" opens the full approval sheet,
 * where the lifetime and sharing can change. */
function AccessCard({ a, repo }: { a: ApprovalModel; repo: string }) {
  return (
    <col w="full" pad={14} gap={8} radius={10} fill={C.accentSoft} border={C.accentLine} borderWidth={1}>
      <row gap={8} align="center">
        <Dot color={C.accent} size={7} />
        <Label>{`Access request · ${a.boxName}`}</Label>
        <box grow={1} />
        <Pill outline>Answer in Discobox</Pill>
      </row>
      <text {...T.headline} wrap w="full">{accessText(a.access, repo)}</text>
      <text {...T.mono} color={C.ink2} wrap w="full">{accessRoute(a.access, repo)}</text>
      <text {...T.caption}>{`${a.credential} · ${grantText(a)}`}</text>
      <row gap={8} pt={4}>
        <Btn k={`agent-approve-${a.id}`} small kind="primary" onPress={go({ op: "agentAnswer", id: a.id, approve: true })}>Approve</Btn>
        <Btn k={`agent-deny-${a.id}`} small onPress={go({ op: "agentAnswer", id: a.id, approve: false })}>Deny</Btn>
        <Btn k={`agent-details-${a.id}`} small kind="ghost" onPress={go({ op: "review", id: a.id })}>Details…</Btn>
      </row>
    </col>
  );
}

/** The manager box the agent proposes, to confirm before it makes it. */
function BoxCard({ g, m }: { g: AgentModel; m: PrototypeModel }) {
  const row = (k: string, v: string) => (
    <row w="full" gap={10}><text {...T.caption} w={90}>{k}</text><text {...T.callout} grow={1} noWrap truncate>{v}</text></row>
  );
  return (
    <col w="full" pad={14} gap={6} radius={10} fill={C.accentSoft} border={C.accentLine} borderWidth={1}>
      <row gap={8} align="center"><Dot color={C.accent} size={7} /><Label>New box</Label></row>
      <text {...T.headline}>{g.name}</text>
      {row("Computer", computerName(m))}
      {row("Source", AGENT_FACTORIES[g.factory ?? 0] ?? "")}
      {row("Works on", AGENT_REPOS[g.repo ?? 0] ?? "")}
      {row("First job", JOBS[g.job ?? 0]?.[0] ?? "")}
      <row gap={8} pt={6}>
        <Btn k="agent-confirm" small kind="primary" onPress={go({ op: "agentConfirm" })}>Create box</Btn>
        <Btn k="agent-forms" small kind="ghost" onPress={go({ op: "begin", fromFactory: true })}>Change it in the form</Btn>
      </row>
    </col>
  );
}

function Choices({ g }: { g: AgentModel }) {
  const choices = agentChoices(g.asking ?? "");
  return (
    <col w="full" gap={6}>
      {choices.map(([title, help], i) => (
        <row key={`agent-choice-${i}`} w="full" px={12} py={8} gap={10} radius={8} fill={C.window} border={C.accentLine} borderWidth={1}
          role="button" label={title} cursor="pointer" focusable hover={C.accentSoft} onPress={go({ op: "agentReply", index: i })}>
          <text {...T.mono} color={C.accent}>{`${i + 1}`}</text>
          <col grow={1} minW={0} gap={1}>
            <text {...T.callout} color={C.ink}>{title}</text>
            <text {...T.caption} noWrap truncate>{help}</text>
          </col>
        </row>
      ))}
    </col>
  );
}

/** What the agent waits on the user for, at the end of the conversation. */
function YourTurn({ g, m }: { g: AgentModel; m: PrototypeModel }) {
  const repo = AGENT_REPOS[g.repo ?? 0] ?? "";
  if (g.asking === "factory" || g.asking === "repo" || g.asking === "job") return <Choices g={g} />;
  if (g.asking === "confirm") return <BoxCard g={g} m={m} />;
  if (g.asking === "approve" || pending(m, "github") !== undefined) {
    return <col w="full" gap={8}>{(["github", "boxes"] as const).map((c) => pending(m, c)).filter((a) => a !== undefined).map((a) => <AccessCard a={a!} repo={repo} />)}</col>;
  }
  return <col />;
}

function Line({ l, i }: { l: ChatLine; i: number }) {
  const k = `agent-line-${i}`;
  if (l.who === "you") {
    return <row key={k} w="full" justify="end"><col maxW={360} px={12} py={8} radius={10} fill={C.block}><text {...T.body} wrap>{l.text}</text></col></row>;
  }
  if (l.who === "tool") {
    return (
      <col key={k} w="full" px={10} py={7} gap={2} radius={8} fill={C.canvas} border={C.line} borderWidth={1}>
        <text {...T.mono} color={C.ink2}>{`› ${l.tool}`}</text>
        <text {...T.caption} color={C.ink} noWrap truncate>{l.text}</text>
      </col>
    );
  }
  if (l.who === "card") {
    return (
      <row key={k} w="full" px={10} py={7} gap={8} radius={8} fill={C.canvas} border={C.line} borderWidth={1} align="center">
        <text {...T.mono} color={C.ink2}>› discobox · request_access</text>
        <text {...T.caption} color={C.ink} grow={1} noWrap truncate>{l.text}</text>
      </row>
    );
  }
  return <col key={k} w="full"><text {...T.body} color={C.ink} wrap w="full">{l.text}</text></col>;
}

function Chat({ lines }: { lines: ChatLine[] }) {
  return (
    <col grow={1} minH={0} w="full" px={24} py={18} gap={12} scrollY>
      {lines.map((l, i) => <Line l={l} i={i} />)}
    </col>
  );
}

/** The same conversation as the agent's own terminal shows it. */
function Terminal({ g, lines }: { g: AgentModel; lines: ChatLine[] }) {
  const a = AGENTS[g.agent] ?? AGENTS[0]!;
  const ink = C.inverse;
  const dim = C.ink3;
  const out: [string, typeof ink][] = [[`${a.name} ${a.version} · onboarding · ~/factory`, dim], ["", dim]];
  for (const l of lines) {
    if (l.who === "you") out.push([`> ${l.text}`, ink]);
    else if (l.who === "agent") out.push([`● ${l.text}`, ink]);
    else if (l.who === "tool") out.push([`● ${l.tool.replace(" · ", ".")}()`, C.accentLine], [`  └ ${l.text}`, dim]);
    else out.push(["● discobox.request_access()", C.accentLine], [`  └ ${l.text}`, dim]);
    out.push(["", dim]);
  }
  return (
    <col grow={1} minH={0} w="full" gap={0}>
      <col grow={1} minH={0} w="full" px={16} py={14} gap={2} fill={C.ink} scrollY>
        {out.map(([t, color], i) => <text key={`agent-term-${i}`} {...T.mono} color={color} wrap w="full">{t === "" ? " " : t}</text>)}
        {g.asking !== undefined && <text {...T.mono} color={C.accentLine}>{"? waiting for you in Discobox"}</text>}
      </col>
    </col>
  );
}

/** One line of what's set up. */
function Mark(p: { on: boolean; now?: boolean; title: string; detail?: string }) {
  return (
    <row w="full" gap={10} align="center" h={30}>
      <row w={18} center>
        {p.on ? <row w={16} h={16} radius={8} center fill={C.ink}><text size={9} weight={700} color={C.inverse}>✓</text></row>
          : p.now === true ? <Dot color={C.accent} size={10} /> : <Dot ring size={10} />}
      </row>
      <text {...T.callout} color={p.on || p.now === true ? C.ink : C.ink3} grow={1}>{p.title}</text>
      {p.detail !== undefined && <text {...T.caption} noWrap truncate maxW={150}>{p.detail}</text>}
    </row>
  );
}

function Progress({ g, m }: { g: AgentModel; m: PrototypeModel }) {
  const manager = g.manager !== undefined ? m.managers[g.manager] : undefined;
  const need = (n: string) => n === "ready" ? "approved" : n === "later" ? "denied" : "";
  const asked = (c: "github" | "boxes") => pending(m, c) !== undefined;
  const a = manager?.assessment;
  const assessment = manager?.report !== undefined ? "report ready" : a !== undefined ? `${STEPS[a.step] ?? ""} · ${a.secondsLeft}s` : "";
  return (
    <col w={300} h="full" fill={C.canvas} px={18} py={18} gap={14} scrollY>
      <col gap={4}>
        <Label>Set up so far</Label>
        <Mark on title={agentName(g.agent)} detail={m.harness?.key ?? "signed in"} />
        <Mark on={g.factory !== undefined} now={g.asking === "factory"} title="Factory" detail={g.factory !== undefined ? AGENT_FACTORIES[g.factory] : ""} />
        <Mark on={g.repo !== undefined && g.job !== undefined} now={g.asking === "repo" || g.asking === "job"} title="Its questions" detail={g.repo !== undefined ? AGENT_REPOS[g.repo] : ""} />
        <Mark on={g.said > 10} now={g.asking === "confirm"} title="Manager box" detail={g.said > 10 ? g.name : ""} />
        <Mark on={g.github !== "missing"} now={asked("github")} title="GitHub" detail={need(g.github)} />
        <Mark on={g.boxes !== "missing"} now={asked("boxes")} title="Discobox API" detail={need(g.boxes)} />
        <Mark on={manager?.report !== undefined} now={a !== undefined} title="First assessment" detail={assessment} />
      </col>
      {manager !== undefined && g.manager !== undefined && (
        <Btn k="agent-open" kind="primary" onPress={go({ op: "openManager", index: g.manager })}>{`Open ${manager.name}`}</Btn>
      )}
      <Hairline />
      <col gap={6}>
        <Label>What it may do</Label>
        <P>It calls Discobox’s actions as tools: read factories, create the manager’s box, ask for access, start the manager. It can’t approve access, and it asks before it creates anything.</P>
      </col>
      <box grow={1} />
      <P>Prototype on sample data. The agent is scripted; nothing reaches a real server.</P>
    </col>
  );
}

export function AgentSetup({ m }: { m: PrototypeModel }) {
  const g = m.agent;
  if (g === undefined) return <col grow={1} />;
  const a = AGENTS[g.agent] ?? AGENTS[0]!;
  const lines = agentLines(g, computerName(m)).slice(0, g.said);
  const turn = g.asking !== undefined || pending(m, "github") !== undefined || pending(m, "boxes") !== undefined;
  const working = !turn && g.said < 19;
  const tab = (k: string, label: string, on: boolean, terminal: boolean) => (
    <row key={k} h={26} px={10} center radius={6} fill={on ? C.window : C.well} border={on ? C.line : C.well} borderWidth={1}
      role="tab" label={label} selected={on} cursor="pointer" focusable onPress={go({ op: "agentPane", terminal })}>
      <text {...T.callout} color={on ? C.ink : C.ink2}>{label}</text>
    </row>
  );
  return (
    <row grow={1} h="full" minW={0}>
      <col grow={1} minW={0} h="full" fill={C.window}>
        <row w="full" px={24} py={12} gap={10} align="center">
          <Tile size={26}>{a.name.slice(0, 1)}</Tile>
          <col gap={0} grow={1} minW={0}>
            <text {...T.headline}>{`Onboarding with ${a.name}`}</text>
            <text {...T.caption}>{`Step 2 of 2 · in the onboarding box on ${computerName(m)}`}</text>
          </col>
          <row gap={2} pad={2} radius={8} fill={C.well}>
            {tab("agent-tab-chat", "Chat", !g.terminal, false)}
            {tab("agent-tab-terminal", "Terminal", g.terminal, true)}
          </row>
          <Pill outline>Simulated</Pill>
        </row>
        <Hairline />
        {g.terminal ? <Terminal g={g} lines={lines} /> : <Chat lines={lines} />}
        <Hairline />
        {turn && (
          // What it waits on stays in view under the conversation: the script can't scroll the
          // conversation to its end.
          <col w="full" px={24} pt={12} pb={4} gap={8} fill={C.canvas}>
            <Label>{`${a.name} is waiting for you`}</Label>
            <YourTurn g={g} m={m} />
          </col>
        )}
        <row w="full" px={24} py={10} gap={10} align="center">
          {working ? <row gap={8} align="center" grow={1}><spinner size={12} /><text {...T.caption}>{`${a.name} is working…`}</text></row>
            : <text {...T.caption} grow={1}>{turn ? "Answer above. In the real app you can also type a reply." : `${a.name} is idle. Ask it anything.`}</text>}
          <Link k="agent-harness" onPress={go({ op: "beginHarness" })}>Agent settings</Link>
          <Link k="agent-forms-footer" onPress={go({ op: "begin", fromFactory: true })}>Use forms instead</Link>
        </row>
      </col>
      <VLine />
      <Progress g={g} m={m} />
    </row>
  );
}
