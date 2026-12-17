// The Needs you page (Act 6 SPEC §4, board 26), from src/ui/psycho/asks_page.rs: on the left, what
// waits on every connected computer, grouped by manager with *Open chat*; on the right, the selected
// request's review (./review.tsx), or a task that needs you. After an answer it says what
// happened and offers *Next request*: it never moves on by itself, so a second press can't land on
// another request.
import { send } from "../send";
import type { IconName } from "@rune/ui";
import type { Ask, AskGroup, AskRow, AsksModel } from "../model";
import { T } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { Card } from "../kit/cards";
import { Empty } from "../kit/empty";
import { Hairline, SelectableRow } from "../kit/rows";
import { Avatar } from "../kit/avatar";
import { NeedCardView } from "./request";
import { ReviewView } from "./review";
import { SetupView } from "./setup";

/** The left side's width (SPEC §4). */
const LIST_WIDTH = 430;
/** In a narrow window the list gives way, down to this, before the review does. */
const LIST_MIN = 280;
const REVIEW_MIN = 340;

const ICONS: Record<string, IconName> = {
  branch: "branch", key: "key", globe: "globe", code: "code", layers: "layers", refresh: "refresh",
  sparkles: "sparkles", alert: "alert", clock: "clock",
};

/** *6 things are waiting: 5 requests and 1 task.* The parts are said only when there are both, so
 * the total reads against the status bar's *Approvals (N)*, which counts requests only. */
function waiting(total: number, requests: number): string {
  if (total === 1) return "1 thing is waiting.";
  const tasks = total - requests;
  const parts = requests > 0 && tasks > 0
    ? `: ${requests === 1 ? "1 request" : `${requests} requests`} and ${tasks === 1 ? "1 task" : `${tasks} tasks`}`
    : "";
  return `${total} things are waiting${parts}. The longest wait comes first.`;
}

function Row({ r }: { r: AskRow }) {
  const said = [r.title, r.detail, r.when].filter((x) => x !== "").join(", ");
  return (
    <SelectableRow variant="card" key={`needs-row-${r.host}-${r.kind}-${r.id}`} selected={r.selected} label={said}
      onPress={() => send.asks({ op: "select", host: r.host, kind: r.kind, id: r.id })}>
      <icon size={16} color="text-secondary">{ICONS[r.icon] ?? "alert"}</icon>
      <col grow={1} minW={0} gap={2}>
        <text size={13.5} weight={500} color="text" noWrap truncate>{r.title}</text>
        {r.detail !== "" && <text {...T.caption} noWrap truncate>{r.detail}</text>}
      </col>
      {r.when !== "" && <text {...T.caption} noWrap>{r.when}</text>}
    </SelectableRow>
  );
}

function Group({ g }: { g: AskGroup }) {
  const title = g.name !== "" ? g.name : "Tasks without a manager";
  const open = g.open;
  return (
    <col key={`needs-group-${g.key}`} w="full" gap={8}>
      <row w="full" h={24} gap={8} align="center">
        {g.avatar !== undefined && <Avatar avatar={g.avatar} size={22} />}
        <text size={14} weight={600} color="text" noWrap truncate shrink minW={0}>{title}</text>
        <text {...T.caption} noWrap>{String(g.rows.length)}</text>
        {g.computer !== undefined && <text {...T.caption} noWrap truncate shrink minW={0}>{`· ${g.computer}`}</text>}
        <box grow={1} />
        {open !== undefined && (
          <Link k={`needs-open-${g.key}`} onPress={() => send.boxes({ op: "select", key: open, shift: false, add: false })}>
            {g.name !== "" ? "Open chat" : "Open task"}
          </Link>
        )}
      </row>
      <Card variant="raised" pad={0} gap={0}>
        <col w="full" role="list" label={title} clip radius={14}>
          {g.rows.map((r, i) => (
            <col key={`needs-item-${r.host}-${r.kind}-${r.id}`} w="full">
              {i > 0 && <Hairline />}
              <Row r={r} />
            </col>
          ))}
        </col>
      </Card>
    </col>
  );
}

/** A task with a problem, or waiting for input: what it is, and *Open*. */
function BoxAsk({ a }: { a: Extract<Ask, { is: "box" }> }) {
  return (
    <Card variant="raised" attention pad={18} gap={10}>
      <row w="full" gap={14} align="center" role="region" label={a.title}>
        <Avatar avatar={a.avatar} size={36} />
        <col grow={1} minW={0} gap={3}>
          <text size={14.5} weight={600} color="text" wrap>{a.title}</text>
          {a.detail !== "" && <text size={13} color="text-secondary" wrap>{a.detail}</text>}
        </col>
        <Button key={`needs-open-box-${a.key.host}-${a.key.box}`} variant="primary" title="Open"
          onPress={() => send.boxes({ op: "select", key: a.key, shift: false, add: false })} />
      </row>
    </Card>
  );
}

function Selected({ m }: { m: AsksModel }) {
  if (m.away !== undefined) {
    // Its computer can't be reached: it may still be waiting, so it is never called answered.
    return (
      <col key="needs-away" w="full" gap={14}>
        <row role="status" label={m.away}><text size={14} color="text-secondary" wrap>{m.away}</text></row>
      </col>
    );
  }
  if (m.answered !== undefined) {
    return (
      <col key="needs-answered" w="full" gap={14}>
        <row gap={10} align="center" role="status" label={m.answered}>
          {!m.denied && <text size={14} weight={700} color="success">✓</text>}
          <text size={14.5} weight={600} color="text" wrap>{m.answered}</text>
        </row>
        {m.total > 0 && (
          <row><Button key="needs-next" variant="primary" title="Next request" onPress={() => send.asks({ op: "next" })} /></row>
        )}
      </col>
    );
  }
  const a = m.selected;
  const interrupted = m.interruption !== undefined && <text key="needs-interruption" size={13} color="warning" wrap>{m.interruption}</text>;
  if (a === undefined) {
    return (
      <col key="needs-nothing" w="full" gap={12}>
        {interrupted}
        {m.nothing !== undefined && <text size={14} color="text-secondary" role="status" label={m.nothing} wrap>{m.nothing}</text>}
      </col>
    );
  }
  if (a.is === "review") return <ReviewView r={a.review} />;
  if (a.is === "setup") return <SetupView s={a.setup} />;
  return (
    <col w="full" gap={12}>
      {interrupted}
      {a.is === "request" ? <NeedCardView c={a.card} /> : <BoxAsk a={a} />}
    </col>
  );
}

export function asksPage(_view: unknown, m: AsksModel) {
  const empty = m.total === 0;
  return (
    <row key="asks-page" w="full" grow={1} minH={0} fill="canvas">
      <col key="needs-list" w={LIST_WIDTH} shrink minW={LIST_MIN} h="full" px={28} pt={28} pb={20} gap={18} scrollY>
        <col w="full" gap={6}>
          <text size={22} weight={600} color="text" role="heading" label="Needs you">Needs you</text>
          {!empty && <text size={13} color="text-secondary" wrap>{waiting(m.total, m.requests)}</text>}
          {m.back !== undefined && <Link k="needs-back" onPress={() => send.asks({ op: "back" })}>{m.back}</Link>}
        </col>
        {m.unreadable && (
          <row w="full" gap={10} align="center">
            {/* One computer refusing while another lists requests is said too, not only when none are listed. */}
            {empty ? <Empty variant="inline">Couldn’t read requests.</Empty> : <text size={13} color="warning" grow={1} wrap>Some requests couldn’t be read.</text>}
            <Button key="needs-refresh" variant="ghost" title="Refresh" onPress={() => send.asks({ op: "refresh" })} />
          </row>
        )}
        {empty && !m.unreadable && m.loaded && <Empty variant="inline">Nothing needs you.</Empty>}
        {m.groups.map((g) => <Group g={g} />)}
      </col>
      <box w={1} h="full" fill="border" />
      <col key="needs-review" grow={1} minW={REVIEW_MIN} h="full" px={32} pt={28} pb={20} gap={14} fill="surface">
        <Selected m={m} />
      </col>
    </row>
  );
}
