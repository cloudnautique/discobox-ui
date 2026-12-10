// The Commands sheet's header and list (UX-SPEC §3.4), from src/ui/psycho/commands.rs. The
// sheet around it and its Done button stay Rust. A leader command runs when pressed.
import { dispatch } from "@app";
import type { CommandsModel } from "../model";
import { CAPTION, HEADLINE, MONO_CAPTION } from "../widgets";

function Heading({ text }: { text: string }) {
  return <text {...HEADLINE}>{text}</text>;
}

function Caption({ text }: { text: string }) {
  return <text {...CAPTION} wrap w="full">{text}</text>;
}

/** `command-NewShell`: the Rust sheet's keys, by variant name. */
function commandKey(id: string): string {
  return `command-${id.charAt(0).toUpperCase()}${id.slice(1)}`;
}

export function commands(_view: unknown, m: CommandsModel) {
  return (
    <col w="full">
      <row w="full" px={20} pt={18} pb={10} gap={8} align="center">
        <icon size={16} color="accent">{"keyboard" as const}</icon>
        <text {...HEADLINE}>Workspace commands</text>
      </row>
      <col w="full" maxH={560} scrollY>
        <col w="full" px={20} pb={16} gap={10}>
          <Heading text={m.mac ? "macOS shortcuts" : "Shortcuts"} />
          <Caption text="Press these shortcuts directly; no leader needed." />
          {m.shortcuts.map((s) => (
            <row w="full">
              <text size={13} color="text" noWrap grow={1}>{s.title}</text>
              <text {...MONO_CAPTION} color="text-secondary" noWrap>{s.keys}</text>
            </row>
          ))}
          <box w="full" h={1} fill="border" />
          <Heading text="Leader shortcuts" />
          <Caption
            text={`Press ${m.leader}, release it, then press a key below. Press the leader twice to send it to the terminal.`} />
          {m.commands.map((c) => (
            <row key={commandKey(c.command)} w="full" py={2} radius={4} cursor="pointer" hover="hover" role="button"
              label={c.title} onPress={() => dispatch({ type: "runCommand", command: c.command })}>
              <text size={13} color="text" noWrap grow={1}>{c.title}</text>
              <text size={12} mono color="text-secondary" noWrap>{c.keys}</text>
            </row>
          ))}
        </col>
      </col>
    </col>
  );
}
