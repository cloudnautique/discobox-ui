// Home of the new shell (docs/design/new-shell/SPEC.md §5), from src/ui/psycho/home.rs: what
// needs you, the managers with their next job, latest report and workers, what changed since you
// were here, and your computers. Before the first manager, the way in (copy verbatim from the
// prototype's setup.tsx, minus its demo-only "Start over").
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { BoxItem, HomeComputer, HomeFeedRow, HomeGo, HomeManager, HomeModel, HomeNeed, HomeWorker } from "../model";
import { Btn, Dot, Hairline, Light, T, boxAttention, boxRunning } from "./kit";

/** A box's light, as the sidebar draws it (`lightOf` in sidebar.tsx). */
function lightOf(b: BoxItem): "attention" | "working" | "done" | "idle" {
  if (b.working) return "working";
  return boxAttention(b) ? "attention" : boxRunning(b) ? "done" : "idle";
}

const FIRST_INTRO = "Every box runs a harness: the coding agent that works in it, Claude Code, Codex, OpenCode or GitHub Copilot. Nothing runs without one, so set it up first. Then it sets up your first manager with you.";

const harnesses = () => dispatch({ type: "harnessesTab", tab: "harnesses" });
const newManager = () => dispatch({ type: "shellNewManager" });

function Body(p: { children?: Child }) {
  return (
    <col key="home" w="full" grow={1} minH={0} px={24} py={32} scrollY fill="canvas" align="center">
      {p.children}
    </col>
  );
}

function Para(p: { children: string }) {
  return <text size={13} color="text-secondary" wrap>{p.children}</text>;
}

function Card(p: { accent?: boolean; pad?: number; gap?: number; children?: Child }) {
  return (
    <col w="full" pad={p.pad ?? 16} gap={p.gap ?? 8} radius={12} fill="surface" border={p.accent === true ? "accent" : "border"} borderWidth={1}>
      {p.children}
    </col>
  );
}

/** One step of the first run. */
function Step(p: { n: string; title: string; body: string; done?: boolean; on: boolean; action?: Child }) {
  const done = p.done === true;
  return (
    <row w="full" gap={14} align="start" opacity={p.on || done ? 1 : 0.55}>
      <row w={26} h={26} radius={13} center fill={done ? "text" : p.on ? "accent" : "canvas"} border={done ? "text" : p.on ? "accent" : "border"} borderWidth={1}>
        <text size={11} weight={700} color={done || p.on ? "on-accent" : "text-secondary"}>{done ? "✓" : p.n}</text>
      </row>
      <col grow={1} minW={0} gap={4}>
        <text size={13} weight={600} color="text">{p.title}</text>
        <Para>{p.body}</Para>
        {p.action}
      </col>
    </row>
  );
}

function FirstRun({ m }: { m: HomeModel }) {
  const resume = m.resume;
  const ready = m.harness !== undefined || resume;
  const name = m.harness?.name ?? "it";
  return (
    <Body>
      <col w="full" maxW={580} gap={22} pt={40}>
        <col gap={6}>
          <text size={26} weight={600} color="text" role="heading" label="First, a harness">First, a harness</text>
          <Para>{FIRST_INTRO}</Para>
        </col>
        <Card pad={20} gap={18}>
          <Step n="1" title={ready ? (m.harness !== undefined ? `${name} is ready` : "Your harness is set up") : "Set up a harness"}
            body={ready ? "Signed in and checked. Signing in set it up for every box that runs it." : "Pick one, sign it in, and let Discobox check that it runs."}
            done={ready} on={!ready}
            action={ready ? undefined : <row pt={4}><Btn k="begin-agent" kind="primary" onPress={newManager}>Set up a harness</Btn></row>} />
          <Hairline />
          <Step n="2" title="Set up your first manager with it"
            body="A conversation with the harness, in a box of its own. It looks at a repository with you and proposes a manager; Discobox creates it, as you, when you confirm."
            on={ready}
            action={ready ? <row pt={4}><Btn k="begin-manager" kind="primary" onPress={newManager}>{resume ? "Continue in Getting started" : `Start with ${name}`}</Btn></row> : undefined} />
        </Card>
      </col>
    </Body>
  );
}

function Heading(p: { children: string; right?: Child }) {
  return (
    <row w="full" gap={10} align="center">
      <text size={14} weight={600} color="text" role="heading" label={p.children} grow={1}>{p.children}</text>
      {p.right}
    </row>
  );
}

function go(g: HomeGo) {
  switch (g.to) {
    case "request": return () => dispatch({ type: "shellReview", host: g.host, kind: g.kind, id: g.id });
    case "box": return () => dispatch({ type: "selectBox", key: g.key, shift: false, add: false });
    case "harnesses": return harnesses;
    default: return undefined;
  }
}

/** What needs you, each with the button that deals with it; one line when nothing does. */
function Needs({ needs }: { needs: HomeNeed[] }) {
  if (needs.length === 0) {
    return (
      <row key="home-needs-none" w="full" gap={8} align="center" px={2}>
        <text size={13} weight={600} color="success">✓</text>
        <text size={13} color="text-secondary">Nothing needs you.</text>
      </row>
    );
  }
  return (
    <col key="home-needs" w="full" gap={8}>
      <Heading right={<text {...T.caption}>{`${needs.length} waiting`}</text>}>Needs you</Heading>
      <Card accent pad={0} gap={0}>
        {needs.map((n, i) => {
          const onPress = go(n.go);
          return (
            <col key={`home-need-${n.id}`} w="full">
              {i > 0 && <Hairline />}
              <row w="full" px={14} py={10} gap={10} align="center">
                <text size={13} color="accent">⚠</text>
                <col grow={1} minW={0} gap={2}>
                  <text size={13} weight={500} color="text" noWrap truncate>{n.text}</text>
                  {n.detail !== undefined && <text {...T.caption} noWrap truncate>{n.detail}</text>}
                </col>
                {n.button !== undefined && onPress !== undefined && <Btn k={`home-need-go-${n.id}`} onPress={onPress}>{n.button}</Btn>}
              </row>
            </col>
          );
        })}
      </Card>
    </col>
  );
}

function WorkerLine({ w, last, animate }: { w: HomeWorker; last: boolean; animate: boolean }) {
  const k = `home-worker-${w.key.host}-${w.key.box}`;
  return (
    <row key={k} w="full" h={26} px={6} gap={8} align="center" radius={6} role="button" label={[w.name, w.state, w.diff === "—" ? undefined : w.diff, w.disk].filter((x) => x !== undefined).join(", ")} focusable
      cursor="pointer" hover="hover" onPress={() => dispatch({ type: "selectBox", key: w.key, shift: false, add: false })}>
      <col w={1} h={26}><box w={1} h={last ? 13 : 26} fill="border" /></col>
      <box w={8} h={1} fill="border" ml={-8} />
      <row w={12} center><Light state={lightOf(w.item)} animate={animate} /></row>
      <text size={12} color="text" grow={1} minW={0} noWrap truncate>{w.name}</text>
      <text {...T.caption} w={64} noWrap>{w.state}</text>
      <text {...T.caption} w={56} noWrap>{w.diff}</text>
      <text {...T.caption} w={72} noWrap>{w.disk ?? ""}</text>
    </row>
  );
}

/** A manager: its next job, its latest report and its workers. The card opens it. */
function ManagerCard({ g, animate }: { g: HomeManager; animate: boolean }) {
  const k = `home-manager-${g.key.host}-${g.key.box}`;
  return (
    <col key={k} w="full" radius={12} fill="surface" border="border" borderWidth={1} pad={14} gap={8} shadow="card"
      role="button" label={g.name} focusable cursor="pointer" hover="hover"
      onPress={() => dispatch({ type: "selectBox", key: g.key, shift: false, add: false })}>
      <row w="full" gap={10} align="center">
        <row w={12} center><Light state={lightOf(g.item)} animate={animate} /></row>
        <text size={14} weight={600} color="text" grow={1} minW={0} noWrap truncate>{g.name}</text>
        {g.stopped && <text {...T.caption}>Stopped</text>}
        {g.next !== undefined && <text {...T.caption} noWrap truncate>{g.next}</text>}
      </row>
      {g.report !== undefined ? (
        <row w="full" gap={12} align="start" pl={22}>
          <col grow={1} minW={0} gap={3}>
            <text size={12.5} weight={600} color="text" noWrap truncate>{g.report.title}</text>
            {g.report.summary !== "" && <text size={12.5} color="text-secondary" wrap>{`“${g.report.summary}”`}</text>}
          </col>
          <text {...T.caption} noWrap>{g.report.when}</text>
        </row>
      ) : (
        <row w="full" pl={22}><text {...T.caption}>{g.filesLoaded || g.stopped ? "No reports yet" : "Reading reports…"}</text></row>
      )}
      {g.workers.length > 0 && (
        <col w="full" pl={16} gap={0}>
          {g.workers.map((w, i) => <WorkerLine w={w} last={i === g.workers.length - 1} animate={animate} />)}
        </col>
      )}
    </col>
  );
}

function Feed(p: { feed: HomeFeedRow[]; wide: boolean }) {
  const feed = p.feed;
  return (
    <col key="home-feed" w={p.wide ? 1 : "full"} grow={p.wide ? 3 : 0} minW={0} gap={8}>
      <Heading>Since you were here</Heading>
      <Card pad={12} gap={2}>
        {feed.length === 0 && <text {...T.caption}>Nothing since you were here.</text>}
        {feed.map((e, i) => (
          <row key={`home-feed-${i}`} w="full" h={24} gap={8} align="center">
            {e.new ? <Dot color="accent" size={6} /> : <text {...T.caption} w={6}>·</text>}
            <text size={12.5} color="text" weight={e.new ? 500 : 400} grow={1} minW={0} noWrap truncate>{e.text}</text>
            <text {...T.caption} noWrap>{e.when}</text>
          </row>
        ))}
      </Card>
    </col>
  );
}

function Computers(p: { computers: HomeComputer[]; wide: boolean }) {
  const computers = p.computers;
  return (
    <col key="home-computers" w={p.wide ? 1 : "full"} grow={p.wide ? 2 : 0} minW={0} gap={8}>
      <Heading>Your computers</Heading>
      {computers.length === 0 && <Card pad={12}><text {...T.caption}>No computer is connected.</text></Card>}
      {computers.map((c) => (
        <col key={`home-computer-${c.host}`} w="full">
          <Card pad={12} gap={4}>
            <row w="full" gap={8} align="center">
              <text size={13} weight={600} color="text" grow={1} minW={0} noWrap truncate>{c.name}</text>
              <text {...T.caption} noWrap>{c.counts}</text>
            </row>
            <text {...T.caption}>{c.disk}</text>
            <row w="full" pt={4}>
              <Btn k={`home-pool-${c.host}`} onPress={() => dispatch({ type: "openPoolResources", host: c.host })}>Pool resources</Btn>
            </row>
            {c.held !== undefined && (
              <row w="full" gap={8} align="center" pt={4}>
                <text size={12} color="text" grow={1} minW={0} wrap>{c.held}</text>
                <Btn k={`home-review-${c.host}`} onPress={() => dispatch({ type: "homeReview", host: c.host })}>Review</Btn>
              </row>
            )}
          </Card>
        </col>
      ))}
    </col>
  );
}

export function home(_view: unknown, m: HomeModel) {
  if (m.state === "loading") {
    return <Body><col w="full" maxW={640} pt={40}><text {...T.caption}>Connecting to Discobox…</text></col></Body>;
  }
  if (m.state === "firstRun") return <FirstRun m={m} />;
  const ask = m.resume
    ? <Btn k="home-continue" kind="primary" onPress={newManager}>Continue in Getting started</Btn>
    : m.state === "ready" && m.harness !== undefined
      ? <Btn k="home-new-manager" onPress={newManager}>New manager</Btn>
      : undefined;
  return (
    <Body>
      <col w="full" maxW={1500} gap={24}>
        <Needs needs={m.needs} />
        <col key="home-managers" w="full" gap={8}>
          <Heading right={ask}>Managers</Heading>
          {m.managers.map((g) => <ManagerCard g={g} animate={m.animate} />)}
        </col>
        {m.wide ? (
          <row key="home-bottom" w="full" gap={24} align="start">
            <Feed feed={m.feed} wide />
            <Computers computers={m.computers} wide />
          </row>
        ) : (
          <col key="home-bottom" w="full" gap={24}>
            <Feed feed={m.feed} wide={false} />
            <Computers computers={m.computers} wide={false} />
          </col>
        )}
      </col>
    </Body>
  );
}
