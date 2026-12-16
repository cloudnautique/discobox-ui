// The selected box's header B (src/ui/psycho/workspace.rs). Menus are Rust popups.
import { dispatch } from "@app";
import type { ManagerTab, BoxHeaderModel, WorkerTab } from "../model";
import { T } from "../kit/text";
import { Button } from "../kit/buttons";
import { Dot, Pill, boxAttention, boxRunning } from "../kit/indicators";
import { StateNote } from "../kit/notes";
import { Avatar } from "../kit/avatar";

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
          {pills.needs > 0 && <Pill variant="action" k="pill-needs" text={`${pills.needs} needs you`} hot onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "overview" } })} />}
          {pills.compact < 4 && pills.workers > 0 && <Pill variant="action" k="pill-workers" text={`${pills.workers} ${pills.workers === 1 ? "worker" : "workers"}`}
            onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "workers" } })} />}
          {pills.compact < 4 && pills.ports > 0 && <Pill variant="action" k="pill-ports" text={`${pills.ports} ${pills.ports === 1 ? "port" : "ports"}`}
            onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "services" } })} />}
          {pills.statsFit && pills.stats !== "" && <Pill variant="action" k="pill-stats" text={pills.stats}
            onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "details" } })} />}
          {pills.compact < 3 && <Pill variant="action" k="pill-usage" text={pills.compact === 0 ? pills.usage.pill : pills.usage.short} hot={pills.usage.hot}
            onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "overview" } })} />}
          <row key="pill-toggle" h={24} px={6} gap={4} center radius={12} role="button" label={pills.open ? "Tuck the panel" : "Open the panel"}
            help={`${pills.open ? "Tuck the panel" : "Open the panel"} (${pills.shortcut})`}
            cursor="pointer" focusable hover="hover" onPress={() => dispatch({ type: "shell", action: { what: "togglePanel" } })}>
            <icon size={14} color="text-tertiary">{"panel" as const}</icon>
          </row>
        </row>
        {mgr === undefined && <Button key="box-desktop" variant="ghost" disabled={!h.desktopEnabled} help="Open this box’s desktop in its own window"
          onPress={() => dispatch({ type: "openDesktopWindow" })} title={h.desktopOpening ? "Opening…" : "Desktop"} />}
        {mgr === undefined && <Button key="box-details" variant={m.details ? "secondary" : "ghost"} onPress={() => dispatch({ type: "toggleDetails" })} title="Details" />}
        {primary !== undefined && (mgr === undefined || primary.id !== "stop") && (
          <Button key="box-primary" variant={primary.id === "stop" ? "secondary" : "primary"} disabled={!primary.enabled || pending}
            onPress={() => dispatch(primary.id === "start" ? { type: "boxes", action: { kind: "start", key } } : { type: "boxes", action: { kind: "confirm", key, action: primary.id } })} title={PRIMARY[primary.id] ?? primary.title} />
        )}
        <Button variant="icon" key="box-more" glyph="ellipsis" help="Box actions" onPress={() => dispatch({ type: "boxMenu", key })} />
      </row>
      {m.state !== undefined && <StateNote k="box-state" title={m.state.title} detail={m.state.detail} state={m.state.kind} />}
      {pending && m.state?.kind !== "working" && (
        <row w="full" px={20} pb={8} gap={8} align="center"><Dot color="accent" size={6} /><text {...T.caption}>Working on it…</text></row>
      )}
      <box w="full" h={1} fill="border" />
    </col>
  );
}
