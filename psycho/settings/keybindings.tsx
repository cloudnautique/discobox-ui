// Settings ▸ Keybindings: app shortcuts, the leader and leader commands. The fields are Rust
// text inputs (`slot`), bound to the window's drafts; saving and restoring go through Rust.
import { sendSettings } from "../send";
import type { Child } from "@rune/ui";
import type { SettingsModel } from "../model";
import { Form, Line } from "../kit/form";
import { CAPTION } from "../kit/text";
import { Button } from "../kit/buttons";
import { Section } from "../kit/cards";
import { Note } from "../kit/notes";

/** A binding row: its title, the field, and the field's error beneath when it has one. */
function Binding(p: { title: string; field: string; error?: string }) {
  return (
    <col px={12} py={7} gap={3}>
      <row w="full" gap={12} align="center">
        <text size={13} color="text" noWrap grow={1}>{p.title}</text>
        <slot name={p.field} />
      </row>
      {p.error !== undefined && <text {...CAPTION} color="danger" wrap w="full">{p.error}</text>}
    </col>
  );
}

function errorProp(error: string | undefined) {
  return error !== undefined ? { error } : {};
}

export function keybindings(m: SettingsModel) {
  const k = m.keybindings!;
  const modifiers = m.mac ? "cmd, shift, option, ctrl" : "ctrl, shift, alt";
  const example = m.mac ? "cmd+n or cmd+shift+[" : "mod+shift+n or mod+tab";
  const shortcuts: Child[] = k.shortcuts.map((s) => (
    <Binding title={s.title} field={`shortcut-${s.id}`} {...errorProp(s.error)} />
  ));
  shortcuts.push(
    <Note variant="form">{`Use ${example}. Modifiers: ${modifiers}. Leave blank to disable. These shortcuts also work in search fields.`}</Note>,
  );
  const commands: Child[] = k.commands.map((c, i) => (
    <Binding title={c.title} field={`command-${i}`} {...errorProp(c.error)} />
  ));
  commands.push(
    <Note variant="form">{"Case matters: A means Shift-A. Separate successive keys with spaces (S 0), alternatives with commas (h, left). Leave blank to unbind. Digits 1–9 select terminal tabs."}</Note>,
  );
  const leader = `Control–${k.leader.toUpperCase()}`;
  return (
    <col w="full" h="full">
      <Form named>{[
        <Section variant="grouped" title="App Shortcuts · No Leader Required" rows={shortcuts} />,
        <Section variant="grouped" title="Leader" rows={[
          <Line label="Start a command with"
            control={<Button variant="menu" key="leader" title={leader} onPress={() => sendSettings.keybindings({ op: "leaderMenu" })} />}
            caption="Press the leader, then a command. Press it twice to send it literally to the terminal. Escape cancels; an unfinished sequence expires after 3 seconds." />,
        ]} />,
        <Section variant="grouped" title="Commands" rows={commands} />,
        <Section variant="grouped" rows={[
          <Note variant="form">{"Use Open tools for task tools, advanced review, and additional agent sessions. Use the task’s action menu for start, stop, archive, repair, and upgrade. Command keys are handled by this app and are not forwarded to the remote shell."}</Note>,
        ]} />,
      ]}</Form>
      <col w="full" px={20} py={14} gap={8} fill="chrome">
        <box pin={{ left: 0, top: 0, right: 0 }} h={1} fill="border" />
        {k.shortcutsError !== undefined && <text {...CAPTION} color="danger">{k.shortcutsError}</text>}
        {k.bindingsError !== undefined && <text {...CAPTION} color="danger">{k.bindingsError}</text>}
        <row w="full" align="center">
          <Button key="restore-keybindings" title="Restore Defaults" onPress={() => sendSettings.keybindings({ op: "restore" })} />
          <box grow={1} />
          <Button key="save-keybindings" title="Save Keybindings" variant="prominent" disabled={!k.canSave}
            {...(k.canSave ? {} : { opacity: 0.45 })} onPress={() => sendSettings.keybindings({ op: "save" })} />
        </row>
      </col>
    </col>
  );
}
