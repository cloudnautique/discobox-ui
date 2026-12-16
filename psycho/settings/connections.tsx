// Settings ▸ Connections: this computer's name, the computers, and what the selected one offers.
// The name field is a Rust text input (`slot`); a row's menu and the editor stay Rust.
import { sendSettings } from "../send";
import type { Child, Color, IconName } from "@rune/ui";
import type { ConnectionRow, RowTone, SettingsModel } from "../model";
import { CALLOUT_MEDIUM, CAPTION, Caption } from "../kit/text";
import { Button } from "../kit/buttons";
import { StatusBadge } from "../kit/indicators";
import { SelectableRow } from "../kit/rows";

const TONES: Record<RowTone, Color> = {
  connected: "success",
  busy: "warning",
  issue: "warning",
  saved: "text-tertiary",
};

function ConnectionOption({ row, index }: { row: ConnectionRow; index: number }) {
  const glyph: IconName = row.local ? "monitor" : "network";
  return (
    <contextMenu menu="connection" computer={row.id}>
      <SelectableRow variant="connection" key={`connection-${index}`} selected={row.selected}
        label={row.name} onPress={() => sendSettings.connections({ op: "select", id: row.id })}>
        <box w={26} center>
          <icon size={18} color="text-secondary">{glyph}</icon>
        </box>
        <col grow={1} minW={0} gap={3}>
          <text size={13} weight="medium" color="text" truncate>{row.name}</text>
          <text {...CAPTION} truncate>{row.subtitle}</text>
        </col>
        <StatusBadge text={row.status} color={TONES[row.tone]} showDot={row.tone !== "saved"} />
      </SelectableRow>
    </contextMenu>
  );
}

export function connections(m: SettingsModel) {
  const c = m.connections!;
  const list: Child[] = [];
  c.rows.forEach((row, i) => {
    if (i > 0) list.push(<box w="full" h={1} fill="border" />);
    list.push(<ConnectionOption row={row} index={i} />);
  });
  const dim = (on: boolean) => (on ? {} : { opacity: 0.45 });
  return (
    <col w="full" h="full" pad={24} gap={16}>
      <row w="full" align="center">
        <row gap={8} align="center">
          <icon size={18} color="accent">{"network" as const}</icon>
          <text size={15} weight="semibold" color="text">Connections</text>
        </row>
        <box grow={1} />
        <row key="connections-add" h={24} px={9} gap={5} align="center" radius={6} fill="surface" border="border"
          borderWidth={1} hover="hover" cursor="pointer" focusable role="button" label="Add Connection"
          onPress={() => sendSettings.connections({ op: "add" })}>
          <icon size={12} color="text">{"plus" as const}</icon>
          <text {...CALLOUT_MEDIUM}>Add Connection</text>
        </row>
      </row>
      <col w="full" gap={6}>
        <row w="full" gap={10} align="center">
          <text size={13} color="text" noWrap>This computer’s name</text>
          <slot name="computer-name" />
        </row>
        <Caption fullWidth text="Used in the sidebar and remote peer registration commands. Leave blank to use the system computer name." />
      </col>
      <col w="full" grow={1} minH={160} radius={8} fill="canvas" border="border" borderWidth={1} scrollY>
        <col w="full">{list}</col>
      </col>
      {c.error !== undefined && <text size={12} color="warning" selectable wrap w="full">{c.error}</text>}
      <row w="full" gap={8} align="center">
        <Button key="connection-edit" title="Edit…" disabled={!c.editable} {...dim(c.editable)}
          onPress={() => sendSettings.connections({ op: "edit" })} />
        <Button key="connection-remove" title="Remove…" disabled={!c.editable} {...dim(c.editable)}
          onPress={() => sendSettings.connections({ op: "remove" })} />
        <box grow={1} />
        {c.live && selectedId(m) !== undefined && (
          <Button key="connection-disconnect" title="Disconnect"
            onPress={() => sendSettings.connections({ op: "disconnect", id: selectedId(m)! })} />
        )}
        {c.connect !== undefined && (
          <Button key="connection-connect" title={c.connect.title} variant="prominent" disabled={!c.connect.enabled}
            {...dim(c.connect.enabled)} onPress={() => sendSettings.connections({ op: "connect", id: selectedId(m)! })} />
        )}
      </row>
      <Caption fullWidth text="Show Tasks returns to the main window and shows tasks on this computer. Other computers stay connected." />
    </col>
  );
}

function selectedId(m: SettingsModel): string | undefined {
  return m.connections!.rows.find((r) => r.selected)?.id;
}
