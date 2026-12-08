// The inspector's Services section. Rust works out which ports belong to which service and
// what is disabled (src/ui/psycho/inspector.rs); this file only lays them out.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { Action, Port, ServiceRow, ServicesModel, TaskServicesModel } from "../model";
import { Button, CALLOUT, CALLOUT_MEDIUM, CALLOUT_SECONDARY, CAPTION, HEADLINE, Hairline, IconButton, MenuButton } from "../widgets";

const capitalized = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

function Heading(p: { title: string; glyph: "monitor" | "network" }) {
  return (
    <row gap={7} align="center">
      <icon size={14} color="text-secondary">{p.glyph}</icon>
      <text {...CALLOUT_MEDIUM}>{p.title}</text>
    </row>
  );
}

function Finding() {
  return (
    <row gap={8} align="center">
      <spinner size={14} />
      <text {...CALLOUT_SECONDARY}>Finding ports…</text>
    </row>
  );
}

function PortRow({ m, port, showName, send }: { m: ServicesModel; port: Port; showName: boolean; send: (action: Action) => void }) {
  const target = { port: port.port, udp: port.udp };
  let open: Child = null;
  if (port.proto === "http" && port.desktop) {
    open = <Button key="open" title="Open Desktop" disabled={m.desktopOpening} onPress={() => send({ type: "openDesktop" })} />;
  } else if (port.proto === "http" || port.proto === "https") {
    open = <Button key="open" title="Open" disabled={!m.canOpen} onPress={() => send({ type: "openPort", ...target })} />;
  } else if (port.proto === "tcp") {
    open = <MenuButton key="open" title="Open" disabled={!m.canOpen} onPress={() => send({ type: "portMenu", ...target })} />;
  }
  return (
    <col key={`port-${port.port}-${port.udp}`} w="full" gap={5} pad={10} fill="canvas" border="border" borderWidth={1} radius={7}>
      {showName && port.name !== undefined && <text {...CALLOUT_MEDIUM}>{port.name}</text>}
      <row gap={6} align="center">
        <text {...CALLOUT} grow={1}>{`Box ${port.port} · ${port.proto.toUpperCase()}`}</text>
        {open}
        <IconButton key="copy" glyph="copy" help="Copy local address" onPress={() => send({ type: "copyAddress", ...target })} />
      </row>
      <wrapAnywhere font="caption" color="text-secondary" selectable>{`On this computer: ${port.address}`}</wrapAnywhere>
    </col>
  );
}

function Service({ m, row, send }: { m: ServicesModel; row: ServiceRow; send: (action: Action) => void }) {
  return (
    <col key={`service-${row.id}`} gap={7} w="full">
      <row gap={8} align="center">
        <text {...CALLOUT_MEDIUM} grow={1}>{row.name}</text>
        <text {...CAPTION}>{capitalized(row.status)}</text>
      </row>
      {row.description !== undefined && <text {...CALLOUT_SECONDARY} wrap>{row.description}</text>}
      {row.ports.map((port) => <PortRow m={m} send={send} port={port} showName={false} />)}
      {row.missing !== undefined && <text {...CAPTION}>{`Declared ports: ${row.missing} · not forwarded`}</text>}
      {row.problem !== undefined && <wrapAnywhere font="caption" color="text-secondary">{row.problem}</wrapAnywhere>}
    </col>
  );
}

export function Services({ m, send = dispatch, embedded = false }: { m: ServicesModel; send?: (action: Action) => void; embedded?: boolean }) {
  const header = (
    <row align="center">
      <text {...HEADLINE} grow={1}>Services and ports</text>
      <IconButton key="refresh-services" glyph="refresh" help="Refresh services" disabled={!m.live || (m.current && m.reading)}
        onPress={() => send({ type: "refreshServices" })} />
    </row>
  );
  if (!m.running) {
    return (
      <col w="full" gap={14} pad={14}>
        {header}
        <text {...CALLOUT_SECONDARY} wrap>Start this box to open its services and ports.</text>
        {embedded && m.current && m.rows.length > 0 && [
          <text {...CALLOUT_MEDIUM}>Last reported services</text>,
          m.rows.map((row) => <Service m={m} row={row} send={send} />),
        ]}
        {embedded && m.savedPorts.length > 0 && (
          <text {...CALLOUT_SECONDARY} wrap>{`Last reported ports: ${m.savedPorts.join(", ")}`}</text>
        )}
      </col>
    );
  }
  if (!m.current || m.loading) {
    return <col w="full" gap={14} pad={14}>{header}{m.loading && <Finding />}</col>;
  }
  return (
    <col w="full" gap={14} pad={14}>
      {header}
      {m.errors.map((message) => <wrapAnywhere font="callout" color="text-secondary" selectable>{message}</wrapAnywhere>)}
      {m.finding && <Finding />}
      {m.desktop.length > 0 && [
        <Heading title="Desktop" glyph="monitor" />,
        m.desktop.map((port) => <PortRow m={m} send={send} port={port} showName={false} />),
        <Hairline />,
      ]}
      {m.rows.map((row) => [<Service m={m} send={send} row={row} />, <Hairline />])}
      {m.other.length > 0 && [
        <Heading title="Other ports" glyph="network" />,
        m.other.map((port) => <PortRow m={m} send={send} port={port} showName={true} />),
      ]}
      {m.empty && <text {...CALLOUT_SECONDARY}>No services or ports reported.</text>}
      <Button key="reconnect-ports" title="Reconnect ports" disabled={!m.live || m.finding}
        onPress={() => send({ type: "reconnectPorts" })} />
      <text {...CAPTION} wrap>
        Desktop opens in the app. Other web ports open in your browser. Other ports provide a local address to copy.
        Forwards stay available while this app is connected.
      </text>
    </col>
  );
}

export function taskServices(_view: unknown, m: TaskServicesModel) {
  return (
    <col key="task-services-body" w="full" grow={1} minH={0} scrollY>
      <Services m={m.services} embedded send={(action) => dispatch({ type: "taskServices", pane: m.pane, action })} />
    </col>
  );
}
