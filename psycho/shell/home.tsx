// Home of the new shell (docs/design/new-shell/SPEC.md §5), from src/ui/psycho/home.rs: what
// needs you, the managers with their next job, latest report and workers, what changed since you
// were here, and your computers. Before the first manager, the way in (copy verbatim from the
// prototype's setup.tsx, minus its demo-only "Start over").
import { dispatch } from "@app";
import type { Child, IconName } from "@rune/ui";
import type { BoxItem, BriefingRun, HomeComputer, HomeFeedRow, HomeGo, HomeManager, HomeModel, HomeNeed, HomeWorker, NeedCard, AnsweredCard } from "../model";
import { Heading, T } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { Card } from "../kit/cards";
import { Toggle } from "../kit/form";
import { Note } from "../kit/notes";
import { Light, boxAttention, boxRunning } from "../kit/indicators";
import { FirstRunStep, Hairline, Header } from "../kit/rows";
import { Avatar } from "../kit/avatar";
import { OutcomeRow } from "../kit/feed";
import { ChevronRow, QuietLine } from "../kit/lines";

/** A box's light, as the sidebar draws it (`lightOf` in sidebar.tsx). */
function lightOf(b: BoxItem): "attention" | "working" | "done" | "idle" {
  if (b.working) return "working";
  return boxAttention(b) ? "attention" : boxRunning(b) ? "done" : "idle";
}

const FIRST_INTRO = "Every manager and task runs a harness: the coding agent that works in it, Claude Code, Codex, OpenCode or GitHub Copilot. Nothing runs without one, so set it up first. Then it sets up your first manager with you.";

const harnesses = () => dispatch({ type: "shell", action: { what: "harnessesTab", tab: "harnesses" } });
const newManager = () => dispatch({ type: "shell", action: { what: "newManager" } });

/** Side padding 28 in one column, else 44. */
function HomeScroll(p: { children?: Child; narrow?: boolean }) {
  return (
    <col key="home" w="full" grow={1} minH={0} px={p.narrow === true ? 28 : 44} pt={30} pb={32} scrollY fill="canvas" align="center">
      {p.children}
    </col>
  );
}

function FirstRun({ m }: { m: HomeModel }) {
  const resume = m.resume;
  const ready = m.harness !== undefined || resume;
  const name = m.harness?.name ?? "it";
  return (
    <HomeScroll>
      <col w="full" maxW={580} gap={22} pt={10}>
        <Header variant="greeting" title={m.greeting} date={m.date}><Briefing runs={m.briefing} /></Header>
        <col gap={6}>
          <text size={26} weight={600} color="text" role="heading" label="First, a harness">First, a harness</text>
          <Note variant="paragraph">{FIRST_INTRO}</Note>
        </col>
        <Card variant="raised" pad={20} gap={18}>
          <FirstRunStep number="1" title={ready ? (m.harness !== undefined ? `${name} is ready` : "Your harness is set up") : "Set up a harness"}
            body={ready ? "Signed in and checked. Signing in set it up for every manager and task that runs it." : "Pick one, sign it in, and let Discobox check that it runs."}
            done={ready} on={!ready}
            action={ready ? undefined : <row pt={4}><Button key="begin-agent" variant="primary" onPress={newManager} title="Set up a harness" /></row>} />
          <Hairline />
          <FirstRunStep number="2" title="Set up your first manager with it"
            body="A conversation with the harness, in a task of its own. It looks at a repository with you and proposes a manager; Discobox creates it, as you, when you confirm."
            on={ready}
            action={ready ? <row pt={4}><Button key="begin-manager" variant="primary" onPress={newManager} title={resume ? "Continue in Getting started" : `Start with ${name}`} /></row> : undefined} />
        </Card>
      </col>
    </HomeScroll>
  );
}

/** `tall`: the height of the New manager button, so side-by-side column headings share a line. */
function go(g: HomeGo) {
  switch (g.to) {
    case "request": return () => dispatch({ type: "shell", action: { what: "review", host: g.host, kind: g.kind, id: g.id } });
    case "box": return () => dispatch({ type: "selectBox", key: g.key, shift: false, add: false });
    case "harnesses": return harnesses;
    case "recognise": return undefined;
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
      <Card variant="raised" attention pad={0} gap={0}>
        {needs.map((n, i) => {
          // The one question that lists what it records: it answers with exactly the ids it drew ticked.
          const rows = n.rows;
          const onPress = n.go.to === "recognise"
            ? () => dispatch({ type: "homeRecognise", ids: rows.filter((r) => r.ticked).map((r) => r.key) })
            : go(n.go);
          return (
            <col key={`home-need-${n.id}`} w="full">
              {i > 0 && <Hairline />}
              <row w="full" px={14} py={10} gap={10} align="center">
                <statusLight light="attention" />
                <col grow={1} minW={0} gap={2}>
                  <text size={13} weight={500} color="text" noWrap truncate>{n.text}</text>
                  {n.detail !== undefined && <text {...T.caption} noWrap={rows.length === 0} truncate={rows.length === 0} wrap={rows.length > 0}>{n.detail}</text>}
                  {rows.length > 0 && (
                    <col w="full" maxH={220} scrollY gap={4} pt={6}>
                      {rows.map((r) => (
                        <Toggle key={`home-recognise-${r.key.host}-${r.key.box}`} name={`home-recognise-${r.key.host}-${r.key.box}`}
                          title={`${r.name} · ${r.computer}`} on={r.ticked} disabled={false}
                          onPress={() => dispatch({ type: "homeRecogniseToggle", key: r.key })} />
                      ))}
                    </col>
                  )}
                </col>
                {n.later !== undefined && <Link k={`home-need-later-${n.id}${n.bind}`} onPress={() => dispatch({ type: "homeRecognise", ids: [] })}>{n.later}</Link>}
                {n.button !== undefined && onPress !== undefined && <Button key={`home-need-go-${n.id}${n.bind}`} variant="secondary" onPress={onPress} title={n.button} />}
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
  const answer = (deny: boolean) => () => g.to === "request" && dispatch({ type: "approvals", action: { op: "answerInline", host: g.host, kind: g.kind, id: g.id, deny, shown: c.shown } });
  const review = go(g);
  // Everything that answers is keyed by the request it was drawn for, so a press made on one
  // request's controls can never land on the next request that takes their place.
  const rid = g.to === "request" ? `${g.host}-${g.kind}-${g.id}` : "none";
  return (
    <col key={`home-needs-card-${rid}`} w="full" px={18} py={16} gap={10} radius={16} fill="surface" border="activity-attention" borderWidth={1.5}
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
          {c.inline && <Button key={`home-card-deny-${rid}${c.bind}`} variant="ghost" disabled={busy} label={`Deny: ${c.title}`} onPress={answer(true)} title="Deny" />}
          {review !== undefined && <Button key={`home-card-review-${rid}${c.bind}`} variant={c.inline ? "secondary" : "primary"} disabled={busy} onPress={review} title="Review" />}
          {c.inline && <Button key={`home-card-allow-${rid}${c.bind}`} variant="primary" disabled={busy} label={`Allow once: ${c.title}`} onPress={answer(false)} title="Allow once" />}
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
    <row key={k} w="full" h={26} px={6} gap={8} align="center" radius={6} role="button" label={[w.name, w.doing, w.state, w.diff === "—" ? undefined : w.diff, w.disk].filter((x) => x !== undefined).join(", ")} focusable
      cursor="pointer" hover="hover" onPress={() => dispatch({ type: "selectBox", key: w.key, shift: false, add: false })}>
      <col w={1} h={26}><box w={1} h={last ? 13 : 26} fill="border" /></col>
      <box w={8} h={1} fill="border" ml={-8} />
      <row w={12} center><Light state={lightOf(w.item)} animate={animate} /></row>
      <row grow={1} minW={0} gap={8} align="center">
        <text size={12.5} weight={500} color="text" shrink minW={0} noWrap truncate>{w.name}</text>
        {w.doing !== undefined && <text size={12} color="text-secondary" grow={1} minW={0} noWrap truncate>{w.doing}</text>}
      </row>
      {/* Board 16: the name, what it is doing, its state and its disk; *ready* is in the label. */}
      <text {...T.caption} w={50} noWrap>{w.state}</text>
      <row w={52} justify="end"><text {...T.caption} noWrap>{w.disk ?? ""}</text></row>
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
function ManagerCard({ g, animate }: { g: HomeManager; animate: boolean }) {
  const k = `home-manager-${g.key.host}-${g.key.box}`;
  const open = () => dispatch({ type: "selectBox", key: g.key, shift: false, add: false });
  return (
    <col key={k} w="full" radius={14} fill="surface" pad={18} gap={12} shadow="card"
      role="button" label={g.name} focusable cursor="pointer" hover="hover"
      onPress={open}>
      <row w="full" gap={12} align="center">
        <Avatar avatar={g.item.avatar} size={38} />
        <col grow={1} minW={0} gap={2}>
          <text size={14.5} weight={600} color="text" noWrap truncate>{g.name}</text>
          <text {...T.caption} noWrap truncate>{g.status}</text>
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
      ) : !g.filesLoaded && !g.stopped ? (
        <text {...T.caption}>Reading reports…</text>
      ) : undefined}
      {g.workers.length > 0 && (
        <col w="full" gap={0}>
          {g.workers.map((w, i) => <WorkerLine w={w} last={i === g.workers.length - 1} animate={animate} />)}
        </col>
      )}
      {g.moreWorkers > 0 && (
        <row w="full" pl={22}><Link k={`${k}-more-workers`} onPress={open}>{g.moreWorkers === 1 ? "1 more task" : `${g.moreWorkers} more tasks`}</Link></row>
      )}
    </col>
  );
}

/** Managers with something going on as cards (two across when wide, tops aligned; one alone stays
 * at most 720), the quiet ones as lines in one card beneath, spanning both. */
function Managers(p: { managers: HomeManager[]; wide: boolean; animate: boolean }) {
  const cards = p.managers.filter((g) => !g.quiet);
  const quiet = p.managers.filter((g) => g.quiet);
  const only = cards.length === 1 ? cards[0] : undefined;
  const pairs: HomeManager[][] = [];
  for (let i = 0; i < cards.length; i += p.wide ? 2 : 1) pairs.push(cards.slice(i, i + (p.wide ? 2 : 1)));
  return (
    <col w="full" gap={14}>
      {p.wide && only !== undefined ? (
        <col w="full" maxW={720}><ManagerCard g={only} animate={p.animate} /></col>
      ) : pairs.map((pair) => (
        <row key={`home-managers-row-${pair.map((g) => `${g.key.host}-${g.key.box}`).join("-")}`} w="full" gap={14} align="start">
          {pair.map((g) => <col w={1} grow={1} minW={0}><ManagerCard g={g} animate={p.animate} /></col>)}
          {p.wide && pair.length === 1 && <col w={1} grow={1} minW={0} />}
        </row>
      ))}
      {quiet.length > 0 && (
        <Card variant="raised" pad={4} gap={0}>
          {quiet.map((g, i) => (
            <col key={`home-quiet-${g.key.host}-${g.key.box}`} w="full">
              {i > 0 && <Hairline />}
              <QuietLine k={`home-manager-${g.key.host}-${g.key.box}`} lead={<Avatar avatar={g.item.avatar} size={26} />}
                name={g.name} status={g.status} note={g.lastReport}
                onPress={() => dispatch({ type: "selectBox", key: g.key, shift: false, add: false })} />
            </col>
          ))}
        </Card>
      )}
    </col>
  );
}

/** Outcomes, one row per box: the icon is `accent` while new, only the name or title is semibold.
 * Six rows (three in one column), the roll-up last; *Show N more* opens the rest in place. */
function Feed(p: { feed: HomeFeedRow[]; title: string; shown: number; open: boolean }) {
  const rows = p.feed;
  const last = rows[rows.length - 1];
  const rollup = last !== undefined && last.icon === "services";
  const visible = p.open || rows.length <= p.shown ? rows : rollup ? [...rows.slice(0, p.shown - 1), last] : rows.slice(0, p.shown);
  const hidden = rows.length - visible.length;
  return (
    <col key="home-feed" w="full" gap={8}>
      <Heading variant="with-action" tall>{p.title}</Heading>
      <Card variant="raised" pad={14} gap={2}>
        {rows.length === 0 && <text {...T.caption}>Nothing since you were here.</text>}
        {visible.map((e) => (
          <OutcomeRow k={`home-feed-${e.key}`} icon={e.icon as IconName} lead={e.lead} strong={e.strong} rest={e.rest} sub={e.sub} when={e.when} fresh={e.new}
            onPress={e.go !== undefined ? feedGo(e.go) : undefined} />
        ))}
        {hidden > 0 && (
          <row w="full" pl={38} pt={4}><Link k="home-feed-more" onPress={() => dispatch({ type: "homeFeedMore" })}>{`Show ${hidden} more`}</Link></row>
        )}
      </Card>
    </col>
  );
}

function feedGo(g: HomeGo) {
  if (g.to === "managerReports") {
    return () => {
      dispatch({ type: "selectBox", key: g.key, shift: false, add: false });
      dispatch({ type: "shell", action: { what: "managerTab", tab: "reports" } });
    };
  }
  return go(g);
}

/** One row per computer, each opening Pool resources; four, those with *Review* first, then *N more*. */
function Computers(p: { computers: HomeComputer[]; open: boolean }) {
  const all = p.computers;
  const shown = p.open || all.length <= 4 ? all : all.slice(0, 4);
  return (
    <col key="home-computers" w="full" gap={8}>
      <Heading variant="with-action">Your computers</Heading>
      <Card key="home-computers-card" variant="raised" pad={6} gap={0}>
        {all.length === 0 && <row px={8} py={6}><text {...T.caption}>No computer is connected.</text></row>}
        {shown.map((c, i) => (
          <col key={`home-computer-${c.host}`} w="full">
            {i > 0 && <Hairline />}
            <ChevronRow k={`home-pool-${c.host}`} icon="computer" title={c.name} caption={c.line}
              onPress={() => dispatch({ type: "openPoolResources", host: c.host })}
              action={c.review ? <Button key={`home-review-${c.host}`} variant="secondary" onPress={() => dispatch({ type: "homeReview", host: c.host })} title="Review" /> : undefined} />
          </col>
        ))}
        {shown.length < all.length && (
          <row w="full" px={14} py={6}><Link k="home-computers-more" onPress={() => dispatch({ type: "homeComputersMore" })}>{`${all.length - shown.length} more`}</Link></row>
        )}
      </Card>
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

function Loading({ m }: { m: HomeModel }) {
  return (
    <HomeScroll>
      <col w="full" maxW={1500} gap={22}>
        <Header variant="greeting" title={m.greeting} date={m.date}><Briefing runs={m.briefing} /></Header>
        <box key="home-loading-briefing" w={640} shrink h={48} radius={10} fill="selection" />
        <row w="full" gap={20}>
          <box key="home-loading-managers" grow={5} h={220} radius={14} fill="selection" />
          <box key="home-loading-side" grow={4} h={220} radius={14} fill="selection" />
        </row>
        <text {...T.caption}>Connecting to Discobox…</text>
      </col>
    </HomeScroll>
  );
}

export function home(_view: unknown, m: HomeModel) {
  if (m.state === "loading") return <Loading m={m} />;
  if (m.state === "firstRun") return <FirstRun m={m} />;
  const ask = m.resume
    ? <Button key="home-continue" variant="primary" onPress={newManager} title="Continue in Getting started" />
    : m.state === "ready" && m.harness !== undefined
      ? <Button key="home-new-manager" variant="secondary" onPress={newManager} title="New manager" />
      : undefined;
  const managers = (
    <col key="home-managers" w="full" gap={8}>
      <Heading variant="with-action" right={ask} tall>Your managers</Heading>
      <Managers managers={m.managers} wide={m.columns === "wide"} animate={m.animate} />
    </col>
  );
  const feed = <Feed feed={m.feed} title={m.feedTitle} shown={m.feedShown} open={m.feedOpen} />;
  const computers = <Computers computers={m.computers} open={m.computersOpen} />;
  // A node is placed once: the side column is built only where it is drawn.
  const side = () => <col key="home-side" w="full" gap={20}>{feed}{computers}</col>;
  return (
    <HomeScroll narrow={m.columns === "one"}>
      <col w="full" maxW={1500} gap={22}>
        <Header variant="greeting" title={m.greeting} date={m.date}><Briefing runs={m.briefing} /></Header>
        {m.answered !== undefined && <AnsweredView a={m.answered} />}
        {m.answered === undefined && m.card !== undefined && <NeedCardView c={m.card} />}
        {m.more > 0 && (
          <row key="home-more" w="full" px={4} gap={6} align="center">
            <Link k="home-more-needs" onPress={() => dispatch({ type: "approvals", action: { op: "inbox" } })}>{`${m.more} more need you`}</Link>
          </row>
        )}
        <Needs needs={m.needs.filter((n) => n.go.to !== "request")} heading={m.card === undefined && m.answered === undefined} />
        {m.columns === "wide" ? (
          <row key="home-columns" w="full" gap={24} align="start">
            <col w={1} grow={1} minW={0}>{managers}</col>
            <col w={400}>{side()}</col>
          </row>
        ) : m.columns === "two" ? (
          <row key="home-columns" w="full" gap={20} align="start">
            <col w={1} grow={5} minW={0}>{managers}</col>
            <col w={1} grow={4} minW={0}>{side()}</col>
          </row>
        ) : (
          <col key="home-columns" w="full" gap={22}>{managers}{feed}{computers}</col>
        )}
      </col>
    </HomeScroll>
  );
}
