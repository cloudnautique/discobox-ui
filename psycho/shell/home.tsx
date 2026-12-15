// Home of the new shell (docs/design/new-shell/SPEC.md §5), from src/ui/psycho/home.rs: what
// needs you, the managers with their next job, latest report and workers, what changed since you
// were here, and your computers. Before the first manager, the way in (copy verbatim from the
// prototype's setup.tsx, minus its demo-only "Start over").
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { BoxItem, BriefingRun, HomeComputer, HomeFeedRow, HomeGo, HomeManager, HomeModel, HomeNeed, HomeWorker, NeedCard, AnsweredCard } from "../model";
import { Avatar, Dot, Hairline, Light, boxAttention, boxRunning } from "./kit";
import { Heading, T } from "../kit/text";
import { Button, Link } from "../kit/buttons";

/** A box's light, as the sidebar draws it (`lightOf` in sidebar.tsx). */
function lightOf(b: BoxItem): "attention" | "working" | "done" | "idle" {
  if (b.working) return "working";
  return boxAttention(b) ? "attention" : boxRunning(b) ? "done" : "idle";
}

const FIRST_INTRO = "Every box runs a harness: the coding agent that works in it, Claude Code, Codex, OpenCode or GitHub Copilot. Nothing runs without one, so set it up first. Then it sets up your first manager with you.";

const harnesses = () => dispatch({ type: "shell", action: { what: "harnessesTab", tab: "harnesses" } });
const newManager = () => dispatch({ type: "shell", action: { what: "newManager" } });

function Body(p: { children?: Child }) {
  return (
    <col key="home" w="full" grow={1} minH={0} px={44} pt={30} pb={32} scrollY fill="canvas" align="center">
      {p.children}
    </col>
  );
}

function Para(p: { children: string }) {
  return <text size={13} color="text-secondary" wrap>{p.children}</text>;
}

function Card(p: { accent?: boolean; pad?: number; gap?: number; fill?: boolean; children?: Child }) {
  return (
    <col w="full" {...(p.fill === true ? { grow: 1 } : {})} pad={p.pad ?? 16} gap={p.gap ?? 8} radius={14} fill="surface" shadow="card"
      {...(p.accent === true ? { border: "activity-attention" as const, borderWidth: 1.5 } : {})}>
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
      <col w="full" maxW={580} gap={22} pt={10}>
        <Header m={m} />
        <col gap={6}>
          <text size={26} weight={600} color="text" role="heading" label="First, a harness">First, a harness</text>
          <Para>{FIRST_INTRO}</Para>
        </col>
        <Card pad={20} gap={18}>
          <Step n="1" title={ready ? (m.harness !== undefined ? `${name} is ready` : "Your harness is set up") : "Set up a harness"}
            body={ready ? "Signed in and checked. Signing in set it up for every box that runs it." : "Pick one, sign it in, and let Discobox check that it runs."}
            done={ready} on={!ready}
            action={ready ? undefined : <row pt={4}><Button key="begin-agent" variant="primary" onPress={newManager}>Set up a harness</Button></row>} />
          <Hairline />
          <Step n="2" title="Set up your first manager with it"
            body="A conversation with the harness, in a box of its own. It looks at a repository with you and proposes a manager; Discobox creates it, as you, when you confirm."
            on={ready}
            action={ready ? <row pt={4}><Button key="begin-manager" variant="primary" onPress={newManager}>{resume ? "Continue in Getting started" : `Start with ${name}`}</Button></row> : undefined} />
        </Card>
      </col>
    </Body>
  );
}

/** `tall`: the height of the New manager button, so side-by-side column headings share a line. */
function go(g: HomeGo) {
  switch (g.to) {
    case "request": return () => dispatch({ type: "shell", action: { what: "review", host: g.host, kind: g.kind, id: g.id } });
    case "box": return () => dispatch({ type: "selectBox", key: g.key, shift: false, add: false });
    case "harnesses": return harnesses;
    case "recognise": return () => dispatch({ type: "homeRecognise", all: true });
    default: return undefined;
  }
}

/** The rows that aren't requests (a box with a problem, one waiting for you, no harness), each
 * with the button that deals with it. */
function Needs({ needs, heading }: { needs: HomeNeed[]; heading: boolean }) {
  if (needs.length === 0) return <box />;
  return (
    <col key="home-needs" w="full" gap={8}>
      {heading && <Heading variant="with-action" right={<text {...T.caption}>{`${needs.length} waiting`}</text>}>Needs you</Heading>}
      <Card accent pad={0} gap={0}>
        {needs.map((n, i) => {
          const onPress = go(n.go);
          return (
            <col key={`home-need-${n.id}`} w="full">
              {i > 0 && <Hairline />}
              <row w="full" px={14} py={10} gap={10} align="center">
                <statusLight light="attention" />
                <col grow={1} minW={0} gap={2}>
                  <text size={13} weight={500} color="text" noWrap truncate>{n.text}</text>
                  {n.detail !== undefined && <text {...T.caption} noWrap truncate>{n.detail}</text>}
                </col>
                {n.later !== undefined && <Link k={`home-need-later-${n.id}`} onPress={() => dispatch({ type: "homeRecognise", all: false })}>{n.later}</Link>}
                {n.button !== undefined && onPress !== undefined && <Button key={`home-need-go-${n.id}`} variant="secondary" onPress={onPress}>{n.button}</Button>}
              </row>
            </col>
          );
        })}
      </Card>
    </col>
  );
}

/** The newest request: who asks, what for and of what; Deny, Review and Allow once. A request that
 * isn't a repository-scoped GitHub one has Review only, which opens the sheet. */
function NeedCardView({ c }: { c: NeedCard }) {
  const busy = c.busy !== undefined;
  const g = c.go;
  const answer = (deny: boolean) => () => g.to === "request" && dispatch({ type: "approvals", action: { op: "answerInline", host: g.host, kind: g.kind, id: g.id, deny } });
  const review = go(g);
  return (
    <col key="home-needs-card" w="full" px={18} py={16} gap={10} radius={16} fill="surface" border="activity-attention" borderWidth={1.5}
      shadow="disco-glow" role="region" label={c.title}>
      <row w="full" gap={14} align="center">
        <Avatar {...(c.avatar !== undefined ? { avatar: c.avatar } : { initials: "!" })} size={36} />
        <col grow={1} minW={0} gap={3}>
          <text size={14.5} weight={600} color="text" wrap>{c.title}</text>
          {c.detail !== "" && <text size={13} color="text-secondary" wrap>{c.detail}</text>}
          {c.chips.length > 0 && (
            <row gap={6} pt={2}>
              {c.chips.map((chip) => (
                <row h={22} px={8} center radius={7} fill="selection"><text size={12} weight={500} color="text-secondary" noWrap>{chip}</text></row>
              ))}
            </row>
          )}
        </col>
        <row gap={8} align="center">
          {c.inline && <Button key="home-card-deny" variant="ghost" disabled={busy} label={`Deny: ${c.title}`} onPress={answer(true)}>Deny</Button>}
          {review !== undefined && <Button key="home-card-review" variant={c.inline ? "secondary" : "primary"} disabled={busy} onPress={review}>Review</Button>}
          {c.inline && <Button key="home-card-allow" variant="primary" disabled={busy} label={`Allow once: ${c.title}`} onPress={answer(false)}>Allow once</Button>}
        </row>
      </row>
      {busy && <text {...T.caption}>{c.busy === "deny" ? "Denying…" : "Allowing…"}</text>}
      {c.error !== undefined && <text size={12} color="warning" wrap>{c.error}</text>}
    </col>
  );
}

/** The card just answered, in its place for a moment. */
function AnsweredView({ a }: { a: AnsweredCard }) {
  return (
    <row key="home-needs-answered" w="full" px={18} py={16} gap={12} align="center" radius={16} fill="surface" shadow="card"
      role="status" label={`${a.result}: ${a.title}`}>
      <text size={14} weight={700} color="success">✓</text>
      <text size={14.5} weight={600} color="text">{a.result}</text>
      <text size={13} color="text-secondary" grow={1} minW={0} noWrap truncate>{a.title}</text>
    </row>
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

/** 24 hourly bars (140×28) of what happened around the manager and its workers, the busiest hour
 * full height and opacity; an empty hour is a 2 px stub at 35%. */
function ActivityBars({ g }: { g: HomeManager }) {
  return (
    <col key="activity-bars" gap={3} align="end" role="img"
      label={`Activity, last 24 hours: ${g.activityEvents === 1 ? "1 event" : `${g.activityEvents} events`}`}>
      <row w={140} h={28} gap={1.8} align="end">
        {g.activity.map((v) => (
          <box w={4} h={Math.max(2, Math.round((28 * v) / 100))} radius={1.5} fill="accent" opacity={0.35 + (0.65 * v) / 100} />
        ))}
      </row>
      <text {...T.caption} color="text-tertiary" noWrap>last 24 h</text>
    </col>
  );
}

/** A manager: its status, its latest report and its workers. The card opens it. */
function ManagerCard({ g, animate, fill }: { g: HomeManager; animate: boolean; fill: boolean }) {
  const k = `home-manager-${g.key.host}-${g.key.box}`;
  const status = [g.stopped ? "Stopped" : g.item.lifecycleTitle, g.next].filter((x) => x !== undefined).join(" · ");
  return (
    <col key={k} w="full" {...(fill ? { grow: 1 } : {})} radius={14} fill="surface" pad={18} gap={12} shadow="card"
      role="button" label={g.name} focusable cursor="pointer" hover="hover"
      onPress={() => dispatch({ type: "selectBox", key: g.key, shift: false, add: false })}>
      <row w="full" gap={12} align="center">
        <Avatar avatar={g.item.avatar} size={38} />
        <col grow={1} minW={0} gap={2}>
          <text size={14.5} weight={600} color="text" noWrap truncate>{g.name}</text>
          <text {...T.caption} noWrap truncate>{status}</text>
        </col>
        <ActivityBars g={g} />
      </row>
      {g.report !== undefined ? (
        <col w="full" pad={10} px={12} gap={3} radius={10} fill="selection">
          <row w="full" gap={12} align="center">
            <text size={13} weight={600} color="text" grow={1} minW={0} noWrap truncate>{g.report.title}</text>
            <text {...T.caption} noWrap>{g.report.when}</text>
          </row>
          {g.report.summary !== "" && <text size={13} color="text-secondary" wrap>{`“${g.report.summary}”`}</text>}
        </col>
      ) : (
        <text {...T.caption}>{g.filesLoaded || g.stopped ? "No reports yet" : "Reading reports…"}</text>
      )}
      {g.workers.length > 0 && (
        <col w="full" gap={0}>
          {g.workers.map((w, i) => <WorkerLine w={w} last={i === g.workers.length - 1} animate={animate} />)}
        </col>
      )}
    </col>
  );
}

function Feed(p: { feed: HomeFeedRow[]; title: string; wide: boolean }) {
  // With nothing new, the last four events, quietly.
  const quiet = !p.feed.some((e) => e.new);
  const feed = quiet ? p.feed.slice(0, 4) : p.feed;
  return (
    <col key="home-feed" w="full" gap={8}>
      <Heading variant="with-action" tall>{p.title}</Heading>
      <Card pad={14} gap={2}>
        {feed.length === 0 && <text {...T.caption}>Nothing since you were here.</text>}
        {feed.map((e, i) => (
          <row key={`home-feed-${i}`} w="full" h={30} gap={10} align="center">
            <row w={28} h={28} radius={8} center fill="selection">
              {e.new ? <Dot color="accent" size={6} /> : <text {...T.caption} color="text-tertiary">·</text>}
            </row>
            <text size={13} color={quiet ? "text-secondary" : "text"} weight={e.new ? 600 : 400} grow={1} minW={0} noWrap truncate>{e.text}</text>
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
    <col key="home-computers" w="full" gap={8} {...(p.wide ? { grow: 1 } : {})}>
      <Heading variant="with-action">Your computers</Heading>
      {computers.length === 0 && <Card pad={12} fill={p.wide}><text {...T.caption}>No computer is connected.</text></Card>}
      {computers.map((c, i) => (
        <col key={`home-computer-${c.host}`} w="full" {...(p.wide && i === computers.length - 1 ? { grow: 1 } : {})}>
          <Card pad={12} gap={4} fill={p.wide && i === computers.length - 1}>
            <row w="full" gap={8} align="center">
              <text size={13} weight={600} color="text" grow={1} minW={0} noWrap truncate>{c.name}</text>
              <text {...T.caption} noWrap>{c.counts}</text>
            </row>
            <text {...T.caption}>{c.disk}</text>
            <row w="full" pt={4}>
              <Button key={`home-pool-${c.host}`} variant="secondary" onPress={() => dispatch({ type: "openPoolResources", host: c.host })}>Pool resources</Button>
            </row>
            {c.held !== undefined && (
              <row w="full" gap={8} align="center" pt={4}>
                <text size={12} color="text" grow={1} minW={0} wrap>{c.held}</text>
                <Button key={`home-review-${c.host}`} variant="secondary" onPress={() => dispatch({ type: "homeReview", host: c.host })}>Review</Button>
              </row>
            )}
          </Card>
        </col>
      ))}
    </col>
  );
}

/** The briefing: one wrapping paragraph, the key facts semibold in `text`, the rest in `text-secondary`. */
function Briefing({ runs }: { runs: BriefingRun[] }) {
  if (runs.length === 0) return <box />;
  const label = runs.map((r) => r.text).join("");
  return (
    <rich key="home-briefing" w="full" maxW={640} size={15.5} wrap role="group" label={label}>
      {runs.map((r) => ({ text: r.text, weight: r.strong ? 600 : 400, color: r.strong ? "text" as const : "text-secondary" as const }))}
    </rich>
  );
}

function Header({ m }: { m: HomeModel }) {
  return (
    <col key="home-header" w="full" gap={6}>
      <text size={13} weight={600} color="text-secondary">{m.date}</text>
      <text size={30} weight={650} tracking={-0.75} color="text" role="heading" label={m.greeting}>{m.greeting}</text>
      <Briefing runs={m.briefing} />
    </col>
  );
}

function Loading({ m }: { m: HomeModel }) {
  return (
    <Body>
      <col w="full" maxW={1500} gap={22}>
        <Header m={m} />
        <box key="home-loading-briefing" w={640} shrink h={48} radius={10} fill="selection" />
        <row w="full" gap={20}>
          <box key="home-loading-managers" grow={5} h={220} radius={14} fill="selection" />
          <box key="home-loading-side" grow={4} h={220} radius={14} fill="selection" />
        </row>
        <text {...T.caption}>Connecting to Discobox…</text>
      </col>
    </Body>
  );
}

export function home(_view: unknown, m: HomeModel) {
  if (m.state === "loading") return <Loading m={m} />;
  if (m.state === "firstRun") return <FirstRun m={m} />;
  const ask = m.resume
    ? <Button key="home-continue" variant="primary" onPress={newManager}>Continue in Getting started</Button>
    : m.state === "ready" && m.harness !== undefined
      ? <Button key="home-new-manager" variant="secondary" onPress={newManager}>New manager</Button>
      : undefined;
  const managers = (
    <col key="home-managers" w="full" gap={8} {...(m.wide ? { grow: 1 } : {})}>
      <Heading variant="with-action" right={ask} tall>Your managers</Heading>
      {m.managers.map((g, i) => <ManagerCard g={g} animate={m.animate} fill={m.wide && i === m.managers.length - 1} />)}
    </col>
  );
  const side = (
    <col key="home-side" w="full" gap={20} {...(m.wide ? { grow: 1 } : {})}>
      <Feed feed={m.feed} title={m.feedTitle} wide={m.wide} />
      <Computers computers={m.computers} wide={m.wide} />
    </col>
  );
  return (
    <Body>
      <col w="full" maxW={1500} gap={22}>
        <Header m={m} />
        {m.answered !== undefined && <AnsweredView a={m.answered} />}
        {m.answered === undefined && m.card !== undefined && <NeedCardView c={m.card} />}
        {m.more > 0 && (
          <row key="home-more" w="full" px={4} gap={6} align="center">
            <Link k="home-more-needs" onPress={() => dispatch({ type: "approvals", action: { op: "inbox" } })}>{`${m.more} more need you`}</Link>
          </row>
        )}
        <Needs needs={m.needs.filter((n) => n.go.to !== "request")} heading={m.card === undefined && m.answered === undefined} />
        {m.wide ? (
          <row key="home-columns" w="full" gap={20} align="stretch">
            <col w={1} grow={5} minW={0}>{managers}</col>
            <col w={1} grow={4} minW={0}>{side}</col>
          </row>
        ) : (
          <col key="home-columns" w="full" gap={22}>{managers}{side}</col>
        )}
      </col>
    </Body>
  );
}
