// A manager's chat (Act 6, docs: SPEC §3, boards 18 and 24), from src/ui/psycho/chat.rs. Read
// only: where the message box will go there is *Open terminal*. Rust puts the thread in a
// scroll that keeps to the bottom, and draws each reply's Markdown (the `chat-reply-{key}` slot).
import { send } from "../send";
import type { ChatItem, ChatModel, TaskRow, ToolCall } from "../model";
import { T } from "../kit/text";
import { Button } from "../kit/buttons";
import { Card } from "../kit/cards";
import { Avatar } from "../kit/avatar";
import { Light, boxLight } from "../kit/indicators";
import { Empty } from "../kit/empty";
import { Bubble, FoldLine, Said, TimeLine, TimedRow } from "../kit/chat";

function Calls(p: { k: string; calls: ToolCall[] }) {
  return (
    <Card variant="outlined" pad={10} gap={10}>
      {p.calls.map((c, i) => (
        <col key={`${p.k}-call-${i}`} w="full" gap={4}>
          <text {...T.caption} weight={600}>{c.tool}</text>
          {c.input !== "" && <text size={11} mono color="text" wrap selectable>{c.input}</text>}
          {c.output !== undefined && c.output !== "" && <text size={11} mono color="text-secondary" wrap selectable>{c.output}</text>}
        </col>
      ))}
    </Card>
  );
}

function Tasks(p: { k: string; tasks: TaskRow[]; animate: boolean }) {
  return (
    <Card variant="outlined" pad={4} gap={0}>
      {p.tasks.map((t) => {
        const b = t.item;
        const k = `chat-task-${b.key.host}-${b.key.box}`;
        return (
          <row key={k} w="full" minH={52} px={10} py={8} gap={12} align="center" radius={8} role="button"
            label={[b.name, b.doing, t.when].filter((x) => x !== undefined && x !== "").join(", ")}
            focusable cursor="pointer" hover="hover" onPress={() => send.chat({ op: "openTask", key: b.key })}>
            <Light state={boxLight(b)} animate={p.animate} />
            <col grow={1} minW={0} gap={2}>
              <text size={13} weight={500} color="text" noWrap truncate>{b.name}</text>
              {b.doing !== undefined && <text {...T.caption} noWrap truncate>{b.doing}</text>}
            </col>
            <text {...T.caption} noWrap>{t.when}</text>
            <icon size={13} color="text-tertiary">{"chevron-right" as const}</icon>
          </row>
        );
      })}
    </Card>
  );
}

/** The manager's side: what it said, ran, started or wrote. */
function theirs(i: ChatItem | undefined): boolean {
  return i !== undefined && (i.is === "reply" || i.is === "tools" || i.is === "tasks" || i.is === "report");
}

function Line(p: { item: ChatItem; m: ChatModel; first: boolean }) {
  const i = p.item;
  // One avatar over a run of what it said.
  const avatar = p.m.manager !== undefined && p.first ? <Avatar avatar={p.m.manager.avatar} size={28} /> : <box w={28} />;
  switch (i.is) {
    case "day":
      return <TimeLine k={`chat-${i.key}`} text={i.text} />;
    case "mine":
      return <Bubble k={`chat-mine-${i.key}`} text={i.text} when={i.when} />;
    case "reply":
      return (
        <Said k={`chat-reply-${i.key}`} avatar={avatar}>
          <col w="full" role="region" label={`${p.m.name}, ${i.when}`}><slot name={`chat-reply-${i.key}`} /></col>
        </Said>
      );
    case "tools":
      return (
        <Said k={`chat-tools-${i.key}`} avatar={avatar}>
          <FoldLine k={`chat-toggle-${i.key}`} glyph={i.running ? "activity" : "check"} text={i.text} open={i.open}
            onPress={() => send.chat({ op: "toggle", key: i.key })} />
          {i.open && <Calls k={`chat-calls-${i.key}`} calls={i.calls} />}
        </Said>
      );
    case "tasks":
      return <Said k={`chat-${i.key}`} avatar={avatar}><Tasks k={i.key} tasks={i.tasks} animate={p.m.animate} /></Said>;
    case "report":
      return (
        <Said k={`chat-${i.key}`} avatar={avatar}>
          <Card variant="outlined" pad={4} gap={0}>
            <row key={`chat-open-${i.key}`} w="full" minH={52} px={10} py={8} gap={12} align="center" radius={8} role="button"
              label={`${i.title}, ${i.when}`} focusable cursor="pointer" hover="hover" onPress={() => send.chat({ op: "openReport", path: i.path })}>
              <icon size={15} color="accent">{"doc" as const}</icon>
              <col grow={1} minW={0} gap={2}>
                <text size={13} weight={500} color="text" noWrap truncate>{i.title}</text>
                <text {...T.caption} noWrap>{i.when}</text>
              </col>
              <icon size={13} color="text-tertiary">{"chevron-right" as const}</icon>
            </row>
          </Card>
        </Said>
      );
    case "updates":
      return (
        <col key={`chat-${i.key}`} w="full" gap={6}>
          <FoldLine k={`chat-toggle-${i.key}`} glyph="clock" text={i.text} caption={i.span} open={i.open} rule
            onPress={() => send.chat({ op: "toggle", key: i.key })} />
          {i.open && (
            <col w="full" px={40} gap={0}>
              {i.rows.map((r) => <TimedRow k={`chat-update-${r.key}`} when={r.when} text={r.text} />)}
              {i.earlier > 0 && (
                <row pl={52} pt={4}>
                  <Button key={`chat-earlier-${i.key}`} variant="compact" title={`Show ${i.earlier} earlier`}
                    onPress={() => send.chat({ op: "showEarlier", key: i.key })} />
                </row>
              )}
            </col>
          )}
        </col>
      );
    case "stopped":
      return <Said k={`chat-${i.key}`} avatar={<box w={28} />}><text {...T.caption}>Stopped</text></Said>;
  }
}

/** The thread. */
export function chat(_view: unknown, m: ChatModel) {
  const empty = m.items.length === 0;
  return (
    <col key="chat" w="full" align="center" px={24} pt={16} pb={12}>
      <col w="full" maxW={760} gap={14} role="region" label={`Conversation with ${m.name}`}>
        {m.older && (
          <row w="full" center>
            <Button key="chat-older" variant="compact" title={m.readingOlder ? "Loading…" : "Load earlier messages"}
              disabled={m.readingOlder} onPress={() => send.chat({ op: "older" })} />
          </row>
        )}
        {empty && !m.loaded && m.error === undefined && <Empty variant="centered" title="Reading the conversation…" />}
        {empty && m.error !== undefined && <Empty variant="centered" title="Can’t read its conversation" />}
        {empty && m.loaded && m.error === undefined && <Empty variant="centered" title="Nothing said yet" />}
        {m.items.map((item, n) => <Line item={item} m={m} first={!theirs(m.items[n - 1])} />)}
      </col>
    </col>
  );
}

/** Where the message box will go: what is happening now, and *Open terminal*. */
export function chatFooter(_view: unknown, m: ChatModel) {
  return (
    <col key="chat-footer" w="full" align="center" px={24} pb={16} pt={4}>
      <col w="full" maxW={760} gap={8}>
        {m.handling !== undefined && (
          <row key="chat-handling" gap={8} align="center" role="status" label={m.handling !== "" ? `Handling an update from ${m.handling}` : "Handling an update"}>
            <Light state="working" animate={m.animate} />
            <text {...T.caption} color="text">{m.handling !== "" ? `Handling an update from ${m.handling}` : "Handling an update"}</text>
          </row>
        )}
        <row w="full" minH={56} px={16} gap={12} align="center" radius={16} fill="surface" border="border" borderWidth={1} shadow="card">
          <text {...T.caption} grow={1} minW={0} wrap>{m.stopped ? `${m.name} is stopped` : `Message ${m.name} in its terminal`}</text>
          <Button key="chat-open-terminal" variant="secondary" title="Open terminal" onPress={() => send.chat({ op: "openTerminal" })} />
        </row>
      </col>
    </col>
  );
}
