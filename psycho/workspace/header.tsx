// The selected box's header and, when it isn't running, the stopped bar under it
// (src/ui/psycho/workspace.rs). Menus are Rust popups; copy is verbatim from the Rust views this
// replaced.
import { dispatch } from "@app";
import type { ManagerTab, BoxHeaderModel, WorkerTab, WorkspaceHeaderModel } from "../model";
import { Avatar, Dot, Pill, boxAttention, boxRunning } from "../shell/kit";
import { CALLOUT, CALLOUT_MEDIUM, CAPTION, T } from "../kit/text";
import { Button } from "../kit/buttons";

/** A 1 pt border along the bottom edge, inside the padding (`border_sides`). */
function BottomBorder() {
  return <box pin={{ left: 0, right: 0, bottom: 0 }} h={1} fill="border" />;
}

function Chip({ label }: { label: string }) {
  return (
    <row h={18} px={6} align="center" radius={4} border="border" borderWidth={1}>
      <text {...CAPTION}>{label}</text>
    </row>
  );
}

function EditorPicker({ m }: { m: WorkspaceHeaderModel }) {
  const { editor } = m;
  const opacity = editor.enabled ? 1 : 0.5;
  const verb = m.box.lifecycle === "running" ? "Open" : "Start and open";
  return (
    <row gap={3} align="center">
      {editor.preferred !== undefined && (
        <Button key="open-preferred-editor" title={editor.preferred.name} disabled={!editor.enabled} opacity={opacity}
          help={`${verb} ${m.box.title} in ${editor.preferred.name}`}
          onPress={() => dispatch({ type: "openEditor", editor: editor.preferred!.id })} />
      )}
      <Button variant="menu" key="editor-picker" title={editor.looking ? "Looking for editors…" : "Editor"}
        disabled={!editor.enabled} opacity={opacity} onPress={() => dispatch({ type: "editorMenu" })} />
    </row>
  );
}

export function workspaceHeader(_view: unknown, m: WorkspaceHeaderModel) {
  const item = m.box;
  const key = item.key;
  const pending = item.pending !== undefined;
  const primary = m.primary;
  return (
    <row w="full" px={16} py={10} gap={10} align="center" fill="chrome">
      <BottomBorder />
        <col grow={1} minW={0} gap={3}>
          <row gap={4} align="center">
            <statusLight light={item.light} working={item.working} animate={m.animateLights} />
            <text size={15} weight="semibold" color="text" truncate>{item.title}</text>
          </row>
          <row gap={8} align="center" pl={22}>
            <text {...CALLOUT} color="text-secondary">{item.thisBox ? `This box · ${item.lifecycleTitle}` : item.lifecycleTitle}</text>
            <row gap={6} align="center">
              {item.repository !== undefined && <Chip label={item.repository} />}
              {item.branch !== undefined && <Chip label={item.branch} />}
            </row>
          </row>
        </col>
        <EditorPicker m={m} />
        <Button variant="icon" key="workspace-tools-menu" glyph="layers" help="Workspace tools"
          onPress={() => dispatch({ type: "toolsMenu" })} />
        <Button key="workspace-files" title={m.filesVisible ? "Terminal" : "Files"}
          onPress={() => dispatch({ type: "toggleFiles" })} />
        <Button key="open-desktop" title={m.desktopOpening ? "Opening…" : "Desktop"} disabled={!m.desktopEnabled}
          help="Open this box’s desktop in its own window" onPress={() => dispatch({ type: "openDesktopWindow" })} />
        {/* The Rust header keeps an empty slot (and its gap) when there is no primary action. */}
        {primary === undefined ? <box /> : (
          <Button key={primary.id} title={primary.title} variant={primary.id !== "stop" ? "prominent" : "compact"} disabled={!primary.enabled}
            opacity={pending ? 0.5 : 1}
            onPress={() =>
              dispatch(primary.id === "start" ? { type: "boxes", action: { kind: "start", key } } : { type: "boxes", action: { kind: "confirm", key, action: primary.id } })
            } />
        )}
        <Button variant="icon" key="box-more" glyph="ellipsis" help="Box actions" onPress={() => dispatch({ type: "boxMenu", key })} />
    </row>
  );
}

export function stoppedBar(_view: unknown, m: WorkspaceHeaderModel) {
  const stopped = m.stopped;
  if (stopped === undefined) return <box />;
  const life = m.box.lifecycle;
  const title = stopped.starting
    ? "Starting box…"
    : life === "stopped" || life === "running"
      ? "Box stopped"
      : `Box · ${m.box.lifecycleTitle}`;
  const detail = stopped.starting
    ? (stopped.preparation ?? "Waiting for Discobox to finish preparing this box.")
    : stopped.archived
      ? "Restore the box to continue working. Saved terminal output is read-only."
      : "Saved terminal output is read-only. Start the box to continue working.";
  const enabled = !stopped.starting && m.box.actions.includes("start");
  return (
    <row key="stopped-bar" w="full" px={16} py={12} gap={10} align="center" fill="chrome">
      <BottomBorder />
        {stopped.starting ? <spinner size={14} /> : <icon size={16} color="text-secondary">{"pause-circle" as const}</icon>}
        <col grow={1} minW={0} gap={3}>
          <text size={12} weight="semibold" color="text">{title}</text>
          <text {...CAPTION} wrap>{detail}</text>
        </col>
        {(stopped.canStart || stopped.starting) && (
          <row key="start-selected" h={24} px={10} gap={6} align="center" radius={6} fill="surface" border="border"
            borderWidth={1} hover="hover" cursor="pointer" focusable role="button" label="Start Box"
            disabled={!enabled} opacity={enabled ? 1 : 0.5}
            onPress={() => enabled && dispatch({ type: "boxes", action: { kind: "start", key: m.box.key } })}>
            <icon size={11} color="accent">{"play" as const}</icon>
            <text {...CALLOUT_MEDIUM}>Start Box</text>
          </row>
        )}
    </row>
  );
}

const PRIMARY: Record<string, string> = { start: "Start", stop: "Stop", unarchive: "Restore" };

/** Header B for a box (docs/design/new-shell/SPEC.md §2): the box and its state, Terminal and
 * Files inline, the pill bar, then Desktop, Details and the primary action. */
export function boxHeader(_view: unknown, m: BoxHeaderModel) {
  const h = m.header;
  const item = h.box;
  const key = item.key;
  const attention = boxAttention(item);
  const running = boxRunning(item);
  const pending = item.pending !== undefined;
  const primary = h.primary;
  const mgr = m.manager;
  const tab = (t: string, icon: "terminal" | "file" | "activity" | "doc" | "clock", on: boolean, press: () => void) => (
    <row key={`box-tab-${t}`} h={26} px={8} gap={5} center radius={7} {...(on ? { fill: "surface" as const, shadow: "control" as const } : {})}
      role="tab" label={t} selected={on} cursor="pointer" focusable hover={on ? "surface" : "hover"}
      {...(on ? {} : { onPress: press })}>
      <icon size={14} color={on ? "text" : "text-secondary"}>{icon}</icon>
      <text size={12.5} weight={500} color={on ? "text" : "text-secondary"} noWrap>{t}</text>
    </row>
  );
  const MANAGER_TABS: [string, "terminal" | "file" | "activity" | "doc" | "clock", ManagerTab][] = [
    ["Terminal", "terminal", "terminal"], ["Files", "file", "files"], ["Overview", "activity", "overview"], ["Reports", "doc", "reports"], ["Jobs", "clock", "jobs"],
  ];
  const worker = m.worker;
  const WORKER_TABS: [string, "terminal" | "file" | "activity" | "doc" | "clock", WorkerTab][] = [
    ["Activity", "activity", "activity"], ["Terminal", "terminal", "terminal"], ["Files", "file", "files"],
  ];
  const tabs = worker !== undefined
    ? WORKER_TABS.map(([t, icon, id]) => tab(t, icon, worker === id, () => dispatch({ type: "shell", action: { what: "workerTab", tab: id } })))
    : mgr !== undefined
    ? MANAGER_TABS.map(([t, icon, id]) => tab(t, icon, mgr.tab === id, () => dispatch({ type: "shell", action: { what: "managerTab", tab: id } })))
    : [tab("Terminal", "terminal", !h.filesVisible, () => dispatch({ type: "toggleFiles" })), tab("Files", "file", h.filesVisible, () => dispatch({ type: "toggleFiles" }))];
  const hot = mgr !== undefined ? mgr.attention : attention;
  const pills = m.pills;
  return (
    <col w="full" fill="chrome">
      <row w="full" h={52} px={14} gap={10} align="center">
        <Avatar avatar={item.avatar} size={28} />
        <col w={120} gap={0}>
          <text size={13} weight={600} color="text" noWrap truncate>{item.title}</text>
          <row gap={5} align="center">
            <Dot color={hot ? "accent" : running ? "success" : "text-tertiary"} ring={!hot && !running} size={6} />
            <text {...T.caption} color={hot ? "accent" : "text-secondary"} noWrap truncate>
              {mgr !== undefined ? mgr.status : m.sub !== "" ? `${item.thisBox ? "This box · " : ""}${item.lifecycleTitle} · ${m.sub}` : item.thisBox ? `This box · ${item.lifecycleTitle}` : item.lifecycleTitle}
            </text>
          </row>
        </col>
        <row gap={2} pad={3} radius={9} fill="selection" role="tablist" label="Pane">{tabs}</row>
        <box grow={1} minW={0} />
        <row key="pill-bar" gap={5} align="center" pad={3} radius={15} {...(pills.open ? { fill: "selection" as const } : {})}>
          {pills.needs > 0 && <Pill k="pill-needs" text={`${pills.needs} needs you`} hot onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "overview" } })} />}
          {pills.compact < 4 && pills.workers > 0 && <Pill k="pill-workers" text={`${pills.workers} ${pills.workers === 1 ? "worker" : "workers"}`}
            onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "workers" } })} />}
          {pills.compact < 4 && pills.ports > 0 && <Pill k="pill-ports" text={`${pills.ports} ${pills.ports === 1 ? "port" : "ports"}`}
            onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "services" } })} />}
          {pills.statsFit && pills.stats !== "" && <Pill k="pill-stats" text={pills.stats}
            onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "details" } })} />}
          {pills.compact < 3 && <Pill k="pill-usage" text={pills.compact === 0 ? pills.usage.pill : pills.usage.short} hot={pills.usage.hot}
            onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "overview" } })} />}
          <row key="pill-toggle" h={24} px={6} gap={4} center radius={12} role="button" label={pills.open ? "Tuck the panel" : "Open the panel"}
            help={`${pills.open ? "Tuck the panel" : "Open the panel"} (${pills.shortcut})`}
            cursor="pointer" focusable hover="hover" onPress={() => dispatch({ type: "shell", action: { what: "togglePanel" } })}>
            <icon size={14} color="text-tertiary">{"panel" as const}</icon>
          </row>
        </row>
        {mgr === undefined && <Button key="box-desktop" variant="ghost" disabled={!h.desktopEnabled} help="Open this box’s desktop in its own window"
          onPress={() => dispatch({ type: "openDesktopWindow" })}>{h.desktopOpening ? "Opening…" : "Desktop"}</Button>}
        {mgr === undefined && <Button key="box-details" variant={m.details ? "secondary" : "ghost"} onPress={() => dispatch({ type: "toggleDetails" })}>Details</Button>}
        {primary !== undefined && (mgr === undefined || primary.id !== "stop") && (
          <Button key="box-primary" variant={primary.id === "stop" ? "secondary" : "primary"} disabled={!primary.enabled || pending}
            onPress={() => dispatch(primary.id === "start" ? { type: "boxes", action: { kind: "start", key } } : { type: "boxes", action: { kind: "confirm", key, action: primary.id } })}>
            {PRIMARY[primary.id] ?? primary.title}
          </Button>
        )}
        <Button variant="icon" key="box-more" glyph="ellipsis" help="Box actions" onPress={() => dispatch({ type: "boxMenu", key })} />
      </row>
      {pending && (
        <row w="full" px={20} pb={8} gap={8} align="center"><Dot color="accent" size={6} /><text {...T.caption}>Working on it…</text></row>
      )}
      <box w="full" h={1} fill="border" />
    </col>
  );
}
