// A manager's message box (Act 6 slice 8; SPEC §3 "Sending", board 23), from
// src/ui/psycho/composer.rs. Rust draws the text field (the `chat-input` slot): Enter sends, and
// Shift+Enter adds a line. Over it, when the box can't send or there is something to know, one
// line says why, with the one thing to do about it.
import { send } from "../send";
import type { ComposerModel } from "../model";
import { T } from "../kit/text";
import { Button } from "../kit/buttons";
import { Light, Pill } from "../kit/indicators";
import type { IconName } from "@rune/ui";

/** The line over the box: its glyph, its words, and what to do. */
function Notice(p: { k: string; glyph: IconName; text: string; action?: { title: string; onPress: () => void } }) {
  return (
    <row key={p.k} w="full" minH={48} pl={16} pr={8} gap={12} align="center" radius={12} fill="selection" role="status" label={p.text}>
      <icon size={15} color="text-secondary">{p.glyph}</icon>
      <text size={13} color="text" grow={1} minW={0} wrap>{p.text}</text>
      {p.action !== undefined && <Button key={`${p.k}-action`} variant="secondary" title={p.action.title} onPress={p.action.onPress} />}
    </row>
  );
}

function notice(m: ComposerModel) {
  const manager = m.manager;
  const terminal = { title: "Open terminal", onPress: () => send.chat({ op: "openTerminal" }) };
  switch (m.state.state) {
    case "stopped":
      return <Notice k="chat-stopped" glyph="clock" text={`${m.name} is stopped`} action={{ title: "Start", onPress: () => send.chat({ op: "start", manager }) }} />;
    case "unsent":
      return <Notice k="chat-unsent" glyph="terminal" text="Unsent text in its terminal" action={terminal} />;
    case "terminalQuestion":
      return <Notice k="chat-question" glyph="terminal" text="It has a question for you" action={{ title: "Answer in terminal", onPress: terminal.onPress }} />;
    case "signIn":
      return <Notice k="chat-sign-in" glyph="key" text="Its sign-in has ended" action={{ title: "Sign in again", onPress: () => send.chat({ op: "signIn", manager }) }} />;
    case "terminal":
      return <Notice k="chat-terminal" glyph="terminal" text={m.state.text} action={terminal} />;
    case "readOnly":
      return <Notice k="chat-read-only" glyph="key" text="You can read this manager but not message it." />;
    case "noChat":
      return <Notice k="chat-no-chat" glyph="terminal" text={`No chat for ${m.state.agent} yet`} action={terminal} />;
    case "ready":
      return undefined;
  }
}

export function chatComposer(_view: unknown, m: ComposerModel) {
  const manager = m.manager;
  const ready = m.state.state === "ready" || m.state.state === "unsent";
  const working = m.state.state === "ready" && m.state.working;
  const stopping = m.state.state === "ready" && m.state.stopping;
  const handling = m.handling !== undefined ? (m.handling !== "" ? `Handling an update from ${m.handling}` : "Handling an update") : undefined;
  return (
    <col key="chat-footer" w="full" align="center" px={24} pb={16} pt={4}>
      <col w="full" maxW={760} gap={8}>
        {handling !== undefined && (
          <row key="chat-handling" gap={8} align="center" role="status" label={handling}>
            <Light state="working" animate={m.animate} />
            <text {...T.caption} color="text">{handling}</text>
          </row>
        )}
        {notice(m)}
        {m.state.state !== "noChat" && m.state.state !== "readOnly" && (
          <col key="chat-box" w="full" px={14} pt={10} pb={8} gap={6} radius={16} fill="surface" border="border" borderWidth={1} shadow="card"
            {...(ready ? {} : { opacity: 0.6 })}>
            {m.about !== undefined && ready && (
              <row w="full">
                <Pill variant="removable" k="chat-about" text={`About ${m.about}`} onRemove={() => send.chat({ op: "leaveTaskOff", manager })} />
              </row>
            )}
            <slot name="chat-input" />
            <row w="full" gap={8} align="center" justify="end">
              {working && (
                <row key="chat-stop" h={28} px={10} gap={6} align="center" radius={8} border="border" borderWidth={1} role="button" label="Stop"
                  help="Stop what it is doing" {...(stopping ? { disabled: true, opacity: 0.5 } : { cursor: "pointer" as const, focusable: true, hover: "hover" as const, onPress: () => send.chat({ op: "stop", manager }) })}>
                  <icon size={13} color="text">{"stop" as const}</icon>
                  <text size={12.5} weight={500} color="text">Stop</text>
                </row>
              )}
              <row key="chat-send" w={30} h={30} center radius={15} fill={m.canSend ? "text" : "selection"} role="button" label="Send"
                help="Send (Enter)" {...(m.canSend ? { cursor: "pointer" as const, focusable: true, onPress: () => send.chat({ op: "send", manager }) } : { disabled: true })}>
                <icon size={15} color={m.canSend ? "canvas" : "text-tertiary"}>{"send" as const}</icon>
              </row>
            </row>
          </col>
        )}
      </col>
    </col>
  );
}
