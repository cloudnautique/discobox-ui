// The bar at the window's foot (docs/design/new-shell/SPEC.md §2, "The status bar"): the sidebar
// and refresh buttons, the approvals count, the box's shells, and what is out of the ordinary (a
// chord waiting for its second key, paused reads, a computer that isn't connected). It is always
// there, so nothing it says resizes the terminal. Its model is src/ui/psycho/statusbar.rs.
import { dispatch } from "@app";
import type { StatusBarModel } from "../model";
import { Button } from "../kit/buttons";
import { Pill, StatusBadge } from "../kit/indicators";
import { Hairline } from "../kit/rows";
import { Caption, MONO_CAPTION } from "../kit/text";

export function statusBar(_view: unknown, m: StatusBarModel) {
  const { approvals, shells, connection } = m;
  return (
    <col key="status-bar" w="full" fill="chrome">
      <Hairline />
      <row w="full" h={30} px={10} gap={8} align="center">
        <Button variant="icon" key="toggle-sidebar" glyph="sidebar" help="Toggle sidebar"
          onPress={() => dispatch({ type: "shell", action: { what: "toggleSidebar" } })} />
        <Pill variant="action" k="approval-inbox" text={approvals.title} hot={approvals.waiting}
          onPress={() => dispatch({ type: "approvals", action: { op: "inbox" } })} />
        {m.hint !== undefined && <text {...MONO_CAPTION} color="text-secondary" noWrap>{m.hint}</text>}
        <box grow={1} minW={0} />
        {connection !== undefined && (
          <row key="status-connection" gap={8} align="center">
            <StatusBadge text={connection.badge} color={connection.trying ? "warning" : "text-secondary"} showDot />
            <Caption text={connection.name} />
            <Button key={`reconnect${connection.bind}`} title="Reconnect"
              onPress={() => dispatch({ type: "shell", action: { what: "reconnect", host: connection.host, server: connection.server } })} />
          </row>
        )}
        {m.refreshOverride !== undefined && (
          <Pill variant="status" color="warning" text={m.refreshOverride}
            help="Settings › Diagnostics changes how often Discobox reads" />
        )}
        {shells?.busy === true && (
          <row key="shell-busy" role="status" label="Opening or closing a shell…"><spinner size={14} /></row>
        )}
        {shells !== undefined && (
          <Pill variant="action" k={`${shells.any ? "toggle-shells" : "first-shell"}${shells.bind}`} text={shells.title} disabled={!shells.enabled}
            {...(shells.help !== undefined ? { help: shells.help } : {})}
            onPress={() => dispatch({ type: "shell", action: { what: shells.any ? "toggleShells" : "newShell", key: shells.key } })} />
        )}
        {shells !== undefined && (
          <Pill variant="action" k="reload-screen" text="Reload terminals"
            onPress={() => dispatch({ type: "shell", action: { what: "reloadTerminals" } })} />
        )}
        <Button variant="icon" key="refresh" glyph="refresh" help="Refresh workspace"
          onPress={() => dispatch({ type: "shell", action: { what: "refresh" } })} />
      </row>
    </col>
  );
}
