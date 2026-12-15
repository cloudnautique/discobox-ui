// The words and controls of the Settings window's sheets. Their frames and footers (with the
// default button) stay Rust (src/ui/settings.rs), so nothing irreversible runs from here.
import { dispatch } from "@app";
import type { Child, IconName } from "@rune/ui";
import type { EditorModel, SettingsSheet } from "../model";
import { Line } from "./form";
import { credential } from "./credential";
import { Caption, HEADLINE, MONO_CAPTION } from "../kit/text";
import { Button } from "../kit/buttons";
import { Section } from "../kit/cards";
import { Note } from "../kit/notes";

const PLACEHOLDER_LABEL = { remote: "Server address", http: "Server address", socket: "Socket address" };

function Disclosure(p: { name: string; title: string; open: boolean; onPress: () => void }) {
  const chevron: IconName = p.open ? "chevron-down" : "chevron-right";
  return (
    <semantics expanded={p.open}>
      <row key={p.name} w="full" px={12} py={9} gap={6} align="center" cursor="pointer" role="button" focusable
        label={p.title} onPress={p.onPress}>
        <icon size={12} color="text-secondary">{chevron}</icon>
        <text size={13} color="text">{p.title}</text>
      </row>
    </semantics>
  );
}

function Enrollment({ e }: { e: EditorModel }) {
  return (
    <col px={24} pb={10} gap={8}>
      <Caption fullWidth text="On the remote computer, enroll this app’s peer ID with Discobox. It uses the OS secure store and can import an existing CLI identity." />
      {e.loadingIdentity && <Caption fullWidth text="Loading identity…" />}
      {e.peerId === undefined ? (
        <row>
          <Button key="show-peer-id" title="Show My Peer ID" disabled={e.loadingIdentity}
            {...(e.loadingIdentity ? { opacity: 0.45 } : {})} onPress={() => dispatch({ type: "showPeerId" })} />
        </row>
      ) : (
        [
          <text {...MONO_CAPTION} selectable>{e.peerId}</text>,
          <row gap={8}>
            <Button key="copy-peer-id" title="Copy Peer ID" onPress={() => dispatch({ type: "copyPeerId" })} />
            <Button key="copy-enrollment" title="Copy Enrollment Command"
              onPress={() => dispatch({ type: "copyEnrollment" })} />
          </row>,
        ]
      )}
    </col>
  );
}

function Advanced({ e }: { e: EditorModel }) {
  return (
    <col px={24} pb={10} gap={8}>
      {e.kind === "remote" && [
        <row w="full" align="center">
          <text size={13} color="text" noWrap grow={1}>Direct connections only</text>
          <switch name="direct-only" label="Direct connections only" on={e.directOnly}
            onToggle={() => dispatch({ type: "setDirectOnly", on: !e.directOnly })} />
        </row>,
        <Caption fullWidth text="Requires an ?addr=IP:port hint. Relays and discovery are disabled." />,
        <row w="full" gap={10} align="center" opacity={e.directOnly ? 0.45 : 1}>
          <text size={13} color="text" noWrap>HTTPS relay URLs</text>
          <slot name="relay-urls" />
        </row>,
      ]}
      <Caption fullWidth text="Testing checks access without switching your active workspace." />
      {e.kind === "socket" && <Caption fullWidth text="Use unix:// for the default server on this computer." />}
    </col>
  );
}

function editor(e: EditorModel) {
  const addressLabel = PLACEHOLDER_LABEL[e.kind];
  const rows: Child[] = [
    <Line label="Name" control={<slot name="connection-name" />} />,
    <Line label="Connect to"
      control={<Button variant="menu" key="connection-kind" title={e.kindTitle} onPress={() => dispatch({ type: "kindMenu" })} />} />,
    <col px={12} py={9} gap={6}>
      <text size={13} color="text" noWrap>{addressLabel}</text>
      <slot name="connection-address" />
    </col>,
  ];
  if (e.kind === "remote") {
    rows.push(<Note variant="form">{"Paste the Discobox address shared by the other computer."}</Note>);
    rows.push(<Disclosure name="enrollment" title="Authorize this computer" open={e.enrollment}
      onPress={() => dispatch({ type: "toggleEnrollment" })} />);
    if (e.enrollment) rows.push(<Enrollment e={e} />);
  }
  rows.push(<Disclosure name="advanced" title="Advanced" open={e.advanced}
    onPress={() => dispatch({ type: "toggleAdvanced" })} />);
  if (e.advanced) rows.push(<Advanced e={e} />);
  return (
    <col w="full">
      <row w="full" px={20} pt={18} pb={10} gap={8} align="center">
        <icon size={16} color="accent">{"network" as const}</icon>
        <text {...HEADLINE}>{e.editing ? "Edit connection" : "Add connection"}</text>
      </row>
      <col w="full" maxH={520} scrollY>
        <col w="full" px={20} gap={12}>
          <Section variant="grouped" rows={rows} />
          {e.tested !== undefined && (
            <row gap={6} align="center">
              <icon size={14} color="success">{"check-circle" as const}</icon>
              <text size={12} color="success">{`Connection to ${e.tested} verified`}</text>
            </row>
          )}
          {e.error !== undefined && <text size={12} color="warning" selectable wrap w="full">{e.error}</text>}
          <Caption fullWidth text="Save now and finish setup later. Testing is optional." />
        </col>
      </col>
    </col>
  );
}

export function settingsSheet(_view: unknown, m: SettingsSheet) {
  switch (m.sheet) {
    case "remove":
      return (
        <col w="full" gap={10}>
          <text {...HEADLINE}>Remove saved computer?</text>
          <Caption fullWidth
            text={`Remove ${m.name}? This removes the saved address. Access and any active connection remain available.`} />
        </col>
      );
    case "editor":
      return editor(m);
    case "credential":
      return credential(m);
  }
}
