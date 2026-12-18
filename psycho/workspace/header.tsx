// The selected box's header B (src/ui/psycho/workspace.rs). Menus are Rust popups.
import { send } from "../send";
import type { ManagerTab, BoxHeaderModel, WorkerTab } from "../model";
import { T } from "../kit/text";
import { Button } from "../kit/buttons";
import { Dot, Pill, boxAttention, boxRunning } from "../kit/indicators";
import { StateNote } from "../kit/notes";
import { Avatar } from "../kit/avatar";
import { TabBar, type TabItem } from "../kit/tabs";

const PRIMARY: Record<string, string> = { start: "Start", stop: "Stop", unarchive: "Restore" };

const MANAGER_TABS: TabItem<ManagerTab>[] = [{ id: "chat", title: "Chat", icon: "activity" }, { id: "reports", title: "Reports", icon: "doc" }];
const WORKER_TABS: TabItem<WorkerTab>[] = [
  { id: "activity", title: "Activity", icon: "activity" }, { id: "terminal", title: "Terminal", icon: "terminal" }, { id: "files", title: "Files", icon: "file" },
];
const BOX_TABS: TabItem<"terminal" | "files">[] = [{ id: "terminal", title: "Terminal", icon: "terminal" }, { id: "files", title: "Files", icon: "file" }];

/** Header B for a box (docs/design/new-shell/SPEC.md §2): the box and its state, Terminal and
 * Files inline, the pill bar, then the editor and workspace tools, Desktop, Details and the
 * primary action. */
export function boxHeader(_view: unknown, m: BoxHeaderModel) {
  const h = m.header;
  const item = h.box;
  const key = item.key;
  const attention = boxAttention(item);
  const running = boxRunning(item);
  const pending = item.pending !== undefined;
  const primary = h.primary;
  const mgr = m.manager;
  const worker = m.worker;
  const tabs = worker !== undefined
    ? <TabBar k="box-tab" label="Pane" tabs={WORKER_TABS} on={worker} onPick={(tab) => send.activity({ op: "tab", tab })} />
    : mgr !== undefined
    ? <TabBar k="box-tab" label="Pane" tabs={MANAGER_TABS} on={mgr.tab} onPick={(tab) => send.managers({ op: "tab", tab })} />
    : <TabBar k="box-tab" label="Pane" tabs={BOX_TABS} on={h.filesVisible ? "files" : "terminal"} onPick={() => send.workspace({ op: "toggleFiles" })} />;
  const hot = mgr !== undefined ? mgr.attention : attention;
  const lit = mgr !== undefined ? mgr.busy : running;
  const pills = m.pills;
  return (
    <col w="full" fill="chrome">
      <row w="full" h={52} px={14} gap={10} align="center">
        <Avatar avatar={item.avatar} size={28} />
        <col w={pills.compact >= 5 ? 80 : 120} gap={0}>
          <text size={13} weight={600} color="text" noWrap truncate>{item.title}</text>
          <row gap={5} align="center">
            <Dot color={hot ? "accent" : lit ? "success" : "text-tertiary"} ring={!hot && !lit} size={6} />
            <text {...T.caption} color={hot ? "accent" : "text-secondary"} noWrap truncate>
              {mgr !== undefined ? mgr.status : m.sub !== "" ? `${item.thisBox ? "This task · " : ""}${item.lifecycleTitle} · ${m.sub}` : item.thisBox ? `This task · ${item.lifecycleTitle}` : item.lifecycleTitle}
            </text>
          </row>
        </col>
        {tabs}
        {m.tasks !== undefined && <Button variant="icon" key="box-tasks" glyph="branch" help={m.tasks ? "Hide tasks" : "Show tasks"} on={m.tasks}
          onPress={() => send.tasks({ op: "toggle" })} />}
        {m.maximized && <Button variant="icon" key="box-restore-layout" glyph="minimize" help="Restore agent layout"
          onPress={() => send.tasks({ op: "maximize" })} />}
        <box grow={1} minW={0} />
        {mgr !== undefined && (
          <row key="manager-bar" gap={6} align="center">
            {pills.needs > 0 && <Pill variant="action" k="pill-needs" text={`Needs you ${pills.needs}`} hot onPress={() => send.pane({ op: "summary" })} />}
            <row key="manager-terminal" h={30} px={10} gap={7} align="center" radius={8} border={mgr.terminal ? "selection" : "border"} borderWidth={1}
              {...(mgr.terminal ? { fill: "selection" as const } : { fill: "surface" as const })} role="button" label="Terminal" selected={mgr.terminal}
              help={`${mgr.terminal ? "Close the terminal" : "Open the terminal"} (${mgr.terminalShortcut})`} focusable cursor="pointer" hover="hover"
              onPress={() => send.pane({ op: "terminal" })}>
              <icon size={14} color="text">{"terminal" as const}</icon>
              <text size={12.5} weight={500} color="text" noWrap>Terminal</text>
              <text {...T.caption} color="text-tertiary" noWrap>{mgr.terminalShortcut}</text>
            </row>
            <Button variant="icon" key="manager-pane-toggle" glyph="panel" on={mgr.pane} help={`${mgr.pane ? "Hide the pane" : "Show the pane"} (${mgr.paneShortcut})`}
              onPress={() => send.panel({ op: "toggle" })} />
          </row>
        )}
        {mgr === undefined && <row key="pill-bar" gap={5} align="center" pad={3} radius={15} {...(pills.open ? { fill: "selection" as const } : {})}>
          {pills.needs > 0 && <Pill variant="action" k="pill-needs" text={`${pills.needs} needs you`} hot onPress={() => send.panel({ op: "open", tab: "overview" })} />}
          {pills.compact < 4 && pills.ports > 0 && <Pill variant="action" k="pill-ports" text={`${pills.ports} ${pills.ports === 1 ? "port" : "ports"}`}
            onPress={() => send.panel({ op: "open", tab: "services" })} />}
          {pills.statsFit && pills.stats !== "" && <Pill variant="action" k="pill-stats" text={pills.stats}
            onPress={() => send.panel({ op: "open", tab: "details" })} />}
          {pills.compact < 3 && <Pill variant="action" k="pill-usage" text={pills.compact === 0 ? pills.usage.pill : pills.usage.short} hot={pills.usage.hot}
            onPress={() => send.panel({ op: "open", tab: "overview" })} />}
          <row key="pill-toggle" h={24} px={6} gap={4} center radius={12} role="button" label={pills.open ? "Tuck the panel" : "Open the panel"}
            help={`${pills.open ? "Tuck the panel" : "Open the panel"} (${pills.shortcut})`}
            cursor="pointer" focusable hover="hover" onPress={() => send.panel({ op: "toggle" })}>
            <icon size={14} color="text-tertiary">{"panel" as const}</icon>
          </row>
        </row>}
        {m.tools !== "menu" && (
          <row key="box-editor" gap={2} align="center">
            {m.tools === "named" && h.editor.preferred !== undefined && (
              <Button key={`open-preferred-editor${h.editor.preferred.bind}`} variant="ghost" title={h.editor.preferred.name} disabled={!h.editor.enabled}
                help={`${running ? "Open" : "Start and open"} ${item.title} in ${h.editor.preferred.name}`}
                onPress={() => send.workspace({ op: "openEditor", key, editor: h.editor.preferred!.id })} />
            )}
            <Button variant="icon" key="editor-picker" glyph="code" help={h.editor.looking ? "Looking for editors…" : "Editor"}
              disabled={!h.editor.enabled} onPress={() => send.workspace({ op: "editorMenu", key })} />
          </row>
        )}
        {(m.tools === "icons" || m.tools === "named") && <Button variant="icon" key="workspace-tools-menu" glyph="layers" help="Workspace tools"
          onPress={() => send.workspace({ op: "toolsMenu", key })} />}
        {mgr === undefined && <Button key="box-desktop" variant="ghost" disabled={!h.desktopEnabled} help="Open this task’s desktop in its own window"
          onPress={() => send.workspace({ op: "openDesktopWindow" })} title={h.desktopOpening ? "Opening…" : "Desktop"} />}
        {mgr === undefined && <Button key="box-details" variant={m.details ? "secondary" : "ghost"} onPress={() => send.workspace({ op: "toggleDetails" })} title="Details" />}
        {primary !== undefined && (mgr === undefined || primary.id !== "stop") && (
          <Button key={`box-primary${primary.bind}`} variant={primary.id === "stop" ? "secondary" : "primary"} disabled={!primary.enabled || pending}
            onPress={() => send.boxes(primary.id === "start" ? { op: "start", key } : { op: "confirm", key, action: primary.id })} title={PRIMARY[primary.id] ?? primary.title} />
        )}
        <Button variant="icon" key="box-more" glyph="ellipsis" help="Task actions" onPress={() => send.workspace({ op: "boxMenu", key })} />
      </row>
      {m.state !== undefined && <StateNote k="box-state" title={m.state.title} detail={m.state.detail} state={m.state.kind} />}
      {pending && m.state?.kind !== "working" && (
        <row w="full" px={20} pb={8} gap={8} align="center"><Dot color="accent" size={6} /><text {...T.caption}>Working on it…</text></row>
      )}
      <box w="full" h={1} fill="border" />
    </col>
  );
}
