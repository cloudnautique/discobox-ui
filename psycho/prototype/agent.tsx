// Onboarding, step 2: a conversation with the agent from step 1 (harness.tsx). It opens by asking
// what repository or project to start with, and you answer in your own words. It asks to read
// the repository (a card you approve), reads it, reports on its issues, pull requests and CI, and
// asks what you'd like to do. It digs into that, then offers a manager to keep at it: a card to
// confirm, and access cards to approve. Cards and "Details…" (the approval sheet) are the only
// forms left. The agent isn't real: it reads what you type with simple rules (prototype.rs), and
// its words are `beatLines` in copy.ts.
import type { AgentModel, ApprovalModel, PrototypeModel } from "../model";
import { Btn, C, Dot, Hairline, Label, Link, P, Pill, T, Tile, VLine, go } from "./kit";
import type { ChatLine } from "./copy";
import { AGENTS, JOBS, REPORT, TOPICS, accessRoute, accessText, agentChoices, agentName, beatLines, computerName, grantText } from "./copy";

const CARD_IDS = { read: "agent-read", github: "agent-github", boxes: "agent-boxes" } as const;

function pending(m: PrototypeModel, card: "read" | "github" | "boxes"): ApprovalModel | undefined {
  return m.approvals.find((a) => a.id === CARD_IDS[card]);
}

function needText(n: string): string {
  return n === "ready" ? "Approved" : n === "later" ? "Denied" : "Waiting";
}

/** An access request the agent raised. Answered here, or with "Details…" in the approval sheet. */
function AccessCard({ a, repo }: { a: ApprovalModel; repo: string }) {
  return (
    <col w="full" pad={14} gap={8} radius={10} fill={C.accentSoft} border={C.accentLine} borderWidth={1}>
      <row gap={8} align="center">
        <Dot color={C.accent} size={7} />
        <Label>{`Access request · ${a.boxName}`}</Label>
        <box grow={1} />
        <Pill outline>Only you can answer</Pill>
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

/** A card once answered, or before its request exists: one quiet line. */
function CardDone({ k, title, state }: { k: string; title: string; state: string }) {
  return (
    <row key={k} w="full" px={10} py={7} gap={8} radius={8} fill={C.canvas} border={C.line} borderWidth={1} align="center">
      <Dot color={state === "Approved" || state === "Set up" ? C.ink : C.ink3} size={6} />
      <text {...T.callout} grow={1} noWrap truncate>{title}</text>
      <text {...T.caption}>{state}</text>
    </row>
  );
}

/** The manager the agent proposes, to confirm before it makes anything. */
function BoxCard({ g, m }: { g: AgentModel; m: PrototypeModel }) {
  const job = JOBS[g.topic === "issues" ? 0 : g.topic === "pulls" ? 1 : 2]?.[0] ?? "";
  const row = (k: string, v: string) => (
    <row w="full" gap={10}><text {...T.caption} w={90}>{k}</text><text {...T.callout} grow={1} noWrap truncate>{v}</text></row>
  );
  return (
    <col w="full" pad={14} gap={6} radius={10} fill={C.accentSoft} border={C.accentLine} borderWidth={1}>
      <row gap={8} align="center"><Dot color={C.accent} size={7} /><Label>New manager</Label></row>
      <text {...T.headline}>{g.name}</text>
      {row("Computer", computerName(m))}
      {row("Works on", g.repo ?? "")}
      {row("Standing job", job)}
      {row("Source", "discobox-ai/factory-demo")}
      <row gap={8} pt={6}>
        <Btn k="agent-confirm" small kind="primary" onPress={go({ op: "agentConfirm" })}>Set it up</Btn>
        <Btn k="agent-forms" small kind="ghost" onPress={go({ op: "begin", fromFactory: true })}>Change it in the form</Btn>
      </row>
    </col>
  );
}

function Stat(p: { n: string; label: string; note: string; hot?: boolean }) {
  return (
    <col grow={1} minW={0} gap={2} pad={12} radius={8} fill={p.hot === true ? C.accentSoft : C.window} border={p.hot === true ? C.accentLine : C.line} borderWidth={1}>
      <text {...T.number} size={22}>{p.n}</text>
      <text {...T.headline}>{p.label}</text>
      <text {...T.caption} wrap w="full">{p.note}</text>
    </col>
  );
}

/** The agent's report on the repository. */
function Report({ repo, limited }: { repo: string; limited: boolean }) {
  const r = REPORT;
  return (
    <col w="full" pad={16} gap={12} radius={10} fill={C.canvas} border={C.line} borderWidth={1}>
      <row gap={8} align="center">
        <Label>{`Report · ${repo}`}</Label>
        <box grow={1} />
        {limited && <Pill>Public data only</Pill>}
      </row>
      <row w="full" gap={10}>
        <Stat n={`${r.issues.open}`} label="Open issues" note={`${r.issues.stale} untouched 30+ days · ${r.issues.unlabelled} unlabelled`} />
        <Stat n={`${r.pulls.open}`} label="Open pull requests" note={`${r.pulls.waiting} waiting on review 7+ days · oldest ${r.pulls.oldest}`} />
        <Stat hot n={`${r.ci.reruns}`} label="CI reruns, 14 days" note={`${r.ci.green} of ${r.ci.runs} runs on main green first time`} />
      </row>
      <col w="full" gap={4}>
        <text {...T.callout}>{`Flaky: ${r.ci.flaky}, failed then passed on retry ${r.ci.flakyFails} times`}</text>
        <text {...T.callout}>{`Slowest job: ${r.ci.slowest}, ${r.ci.slowestTime} on average`}</text>
        <text {...T.callout}>{`${r.issues.newThisWeek} new issues this week; ${r.pulls.drafts} draft pull requests`}</text>
      </col>
    </col>
  );
}

function Line({ l, i, g, m }: { l: ChatLine; i: number; g: AgentModel; m: PrototypeModel }) {
  const k = `agent-line-${i}`;
  const repo = g.repo ?? "";
  switch (l.who) {
    case "you":
      return <row key={k} w="full" justify="end"><col maxW={420} px={12} py={8} radius={10} fill={C.block}><text {...T.body} wrap>{l.text}</text></col></row>;
    case "agent":
      return <col key={k} w="full"><text {...T.body} color={C.ink} wrap w="full">{l.text}</text></col>;
    case "tool":
      return (
        <row key={k} w="full" px={10} py={6} gap={10} radius={8} fill={C.canvas} border={C.line} borderWidth={1} align="center">
          <text {...T.mono} color={C.ink2} noWrap>{`› ${l.tool}`}</text>
          <text {...T.caption} color={C.ink} grow={1} noWrap truncate>{l.text}</text>
        </row>
      );
    case "report":
      return <col key={k} w="full"><Report repo={l.repo} limited={l.limited} /></col>;
    case "card": {
      if (l.card === "box") {
        return g.phase === "confirm" && !g.working
          ? <col key={k} w="full"><BoxCard g={g} m={m} /></col>
          : <CardDone k={k} title={`New manager · ${l.text}`} state={g.phase === "confirm" ? "Waiting" : "Set up"} />;
      }
      const a = pending(m, l.card);
      if (a !== undefined) return <col key={k} w="full"><AccessCard a={a} repo={repo} /></col>;
      const need = l.card === "read" ? g.read : l.card === "github" ? g.github : g.boxes;
      return <CardDone k={k} title={l.text} state={needText(need)} />;
    }
  }
}

/** The chat's composer: suggestions, and a field to type in. Return sends. */
function Composer({ g }: { g: AgentModel }) {
  const listening = !g.working && (g.phase === "repo" || g.phase === "goal" || g.phase === "running");
  const choices = listening ? agentChoices(g.phase) : [];
  const placeholder = !listening
    ? g.working ? `${agentName(g.agent)} is working…` : "Answer the card above"
    : g.phase === "repo" ? "owner/repo, a GitHub URL, or a project name" : "Tell it what you’d like to do";
  return (
    <col w="full" px={24} pt={10} pb={8} gap={8} fill={C.canvas}>
      {choices.length > 0 && (
        <row w="full" gap={6}>
          {choices.map((c, i) => (
            <row key={`agent-choice-${i}`} h={28} px={10} center radius={14} fill={C.window} border={C.accentLine} borderWidth={1}
              role="button" label={c} cursor="pointer" focusable hover={C.accentSoft} onPress={go({ op: "agentReply", index: i })}>
              <text {...T.callout} color={C.accent} noWrap>{c}</text>
            </row>
          ))}
        </row>
      )}
      <row w="full" gap={8} align="center" opacity={listening ? 1 : 0.55}>
        <col grow={1} minW={0}><protoField field="chat" placeholder={placeholder} /></col>
        <Btn k="agent-send" kind="primary" disabled={!listening} onPress={go({ op: "agentSend" })}>Send</Btn>
      </row>
    </col>
  );
}

/** The same conversation as the agent's own terminal shows it. */
function Terminal({ g, lines }: { g: AgentModel; lines: ChatLine[] }) {
  const a = AGENTS[g.agent] ?? AGENTS[0]!;
  const ink = C.inverse;
  const dim = C.ink3;
  const out: [string, typeof ink][] = [[`${a.name} ${a.version} · onboarding · ~/work`, dim], ["", dim]];
  for (const l of lines) {
    if (l.who === "you") out.push([`> ${l.text}`, ink]);
    else if (l.who === "agent") out.push([`● ${l.text}`, ink]);
    else if (l.who === "tool") out.push([`● ${l.tool.replace(" · ", ".")}()`, C.accentLine], [`  └ ${l.text}`, dim]);
    else if (l.who === "report") out.push([`● report(${l.repo})`, C.accentLine], [`  └ ${REPORT.issues.open} issues · ${REPORT.pulls.open} PRs · ${REPORT.ci.reruns} CI reruns`, dim]);
    else out.push(["● discobox.request()", C.accentLine], [`  └ ${l.text} · answer in Discobox`, dim]);
    out.push(["", dim]);
  }
  return (
    <col grow={1} minH={0} w="full" px={16} py={14} gap={2} fill={C.ink} scrollY>
      {out.map(([t, color], i) => <text key={`agent-term-${i}`} {...T.mono} color={color} wrap w="full">{t === "" ? " " : t}</text>)}
    </col>
  );
}

/** Cards still waiting, pinned under the terminal (the chat shows them in place). */
function PinnedCards({ g, m }: { g: AgentModel; m: PrototypeModel }) {
  const cards = (["read", "github", "boxes"] as const).map((c) => pending(m, c)).filter((a) => a !== undefined);
  const box = g.phase === "confirm" && !g.working;
  if (cards.length === 0 && !box) return <col />;
  return (
    <col w="full" px={24} pt={12} pb={4} gap={8} fill={C.canvas}>
      {box && <BoxCard g={g} m={m} />}
      {cards.map((a) => <AccessCard a={a!} repo={g.repo ?? ""} />)}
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

const PHASES = ["repo", "read", "goal", "confirm", "access", "running"];

function Progress({ g, m }: { g: AgentModel; m: PrototypeModel }) {
  const manager = g.manager !== undefined ? m.managers[g.manager] : undefined;
  const past = (p: string) => PHASES.indexOf(g.phase) > PHASES.indexOf(p);
  const reported = g.said.some((b) => b.kind === "report");
  const topic = TOPICS.find((t) => t.topic === g.topic);
  const answered = g.github !== "missing" && g.boxes !== "missing";
  return (
    <col w={290} h="full" fill={C.canvas} px={18} py={18} gap={14} scrollY>
      <col gap={4}>
        <Label>So far</Label>
        <Mark on title={agentName(g.agent)} detail={m.harness?.key ?? "signed in"} />
        <Mark on={g.repo !== undefined} now={g.phase === "repo"} title="Repository" detail={g.repo ?? ""} />
        <Mark on={g.read !== "missing"} now={pending(m, "read") !== undefined} title="Read access" detail={g.read === "missing" ? "" : needText(g.read).toLowerCase()} />
        <Mark on={reported} now={g.phase === "goal" && g.working} title="Report" detail={reported ? `${REPORT.ci.reruns} CI reruns` : ""} />
        <Mark on={topic !== undefined} now={g.phase === "goal" && !g.working} title="What to work on" detail={topic?.ask ?? ""} />
        <Mark on={past("confirm")} now={g.phase === "confirm"} title="Manager" detail={past("confirm") ? g.name : ""} />
        <Mark on={answered} now={g.phase === "access"} title="Its access" detail={answered ? "answered" : ""} />
      </col>
      {manager !== undefined && g.manager !== undefined && (
        <Btn k="agent-open" kind="primary" onPress={go({ op: "openManager", index: g.manager })}>{`Open ${manager.name}`}</Btn>
      )}
      <Hairline />
      <col gap={6}>
        <Label>What it may do</Label>
        <P>Read what you let it read, ask you questions, and ask for access. It can’t approve access, and it asks before it creates anything.</P>
      </col>
      <box grow={1} />
      <P>Prototype on sample data. The agent is scripted and reads what you type with simple rules; nothing reaches a real server.</P>
    </col>
  );
}

export function AgentSetup({ m }: { m: PrototypeModel }) {
  const g = m.agent;
  if (g === undefined) return <col grow={1} />;
  const a = AGENTS[g.agent] ?? AGENTS[0]!;
  const lines = g.said.flatMap((b) => beatLines(b, a.name, computerName(m)));
  const tab = (k: string, label: string, on: boolean, terminal: boolean) => (
    <row key={k} h={26} px={10} center radius={6} fill={on ? C.window : C.well} border={on ? C.line : C.well} borderWidth={1}
      role="tab" label={label} selected={on} cursor="pointer" focusable onPress={go({ op: "agentPane", terminal })}>
      <text {...T.callout} color={on ? C.ink : C.ink2}>{label}</text>
    </row>
  );
  // A script can't scroll the conversation to its end, so the chat starts at the latest
  // exchange: the agent's last question, your answer and what followed. The rest is folded.
  const lastYou = lines.map((l) => l.who).lastIndexOf("you");
  const start = Math.max(0, lastYou - 1);
  return (
    <row grow={1} h="full" minW={0}>
      <col grow={1} minW={0} h="full" fill={C.window}>
        <row w="full" px={24} py={12} gap={10} align="center">
          <Tile size={26}>{a.name.slice(0, 1)}</Tile>
          <col gap={0} grow={1} minW={0}>
            <text {...T.headline}>{`Getting started with ${a.name}`}</text>
            <text {...T.caption}>{`Step 2 of 2 · in the onboarding box on ${computerName(m)}`}</text>
          </col>
          <row gap={2} pad={2} radius={8} fill={C.well}>
            {tab("agent-tab-chat", "Chat", !g.terminal, false)}
            {tab("agent-tab-terminal", "Terminal", g.terminal, true)}
          </row>
          <Pill outline>Simulated</Pill>
        </row>
        <Hairline />
        {g.terminal
          ? <Terminal g={g} lines={lines} />
          : (
            <col grow={1} minH={0} w="full" px={24} py={18} gap={12} scrollY>
              {start > 0 && <text {...T.caption} color={C.ink3}>{`${start} earlier ${start === 1 ? "line" : "lines"} · Terminal shows the whole conversation`}</text>}
              {lines.slice(start).map((l, i) => <Line l={l} i={start + i} g={g} m={m} />)}
              {g.working && <row gap={8} align="center"><spinner size={12} /><text {...T.caption}>{`${a.name} is working…`}</text></row>}
            </col>
          )}
        {g.terminal && <PinnedCards g={g} m={m} />}
        <Hairline />
        <Composer g={g} />
        <row w="full" px={24} pb={10} gap={12} align="center" fill={C.canvas}>
          <box grow={1} />
          <Link k="agent-harness" onPress={go({ op: "beginHarness" })}>Agent settings</Link>
          <Link k="agent-forms-footer" onPress={go({ op: "begin", fromFactory: true })}>Use forms instead</Link>
        </row>
      </col>
      <VLine />
      <Progress g={g} m={m} />
    </row>
  );
}
