// The selected box's header and, when it isn't running, the stopped bar under it
// (src/ui/psycho/workspace.rs). Menus are Rust popups; copy is verbatim from the Rust views this
// replaced.
import { dispatch } from "@app";
import type { WorkspaceHeaderModel } from "../model";
import { Button, CALLOUT, CALLOUT_MEDIUM, CAPTION, IconButton, MenuButton } from "../widgets";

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
      <MenuButton key="editor-picker" title={editor.looking ? "Looking for editors…" : "Editor"}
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
            <text {...CALLOUT} color="text-secondary">{item.lifecycleTitle}</text>
            <row gap={6} align="center">
              {item.repository !== undefined && <Chip label={item.repository} />}
              {item.branch !== undefined && <Chip label={item.branch} />}
            </row>
          </row>
        </col>
        <EditorPicker m={m} />
        <IconButton key="workspace-tools-menu" glyph="layers" help="Workspace tools"
          onPress={() => dispatch({ type: "toolsMenu" })} />
        <Button key="workspace-files" title={m.filesVisible ? "Terminal" : "Files"}
          onPress={() => dispatch({ type: "toggleFiles" })} />
        <Button key="open-desktop" title={m.desktopOpening ? "Opening…" : "Desktop"} disabled={!m.desktopEnabled}
          help="Open this box’s desktop in its own window" onPress={() => dispatch({ type: "openDesktopWindow" })} />
        {/* The Rust header keeps an empty slot (and its gap) when there is no primary action. */}
        {primary === undefined ? <box /> : (
          <Button key={primary.id} title={primary.title} prominent={primary.id !== "stop"} disabled={!primary.enabled}
            opacity={pending ? 0.5 : 1}
            onPress={() =>
              dispatch(primary.id === "start" ? { type: "startBox", key } : { type: "confirmBox", key, action: primary.id })
            } />
        )}
        <IconButton key="box-more" glyph="ellipsis" help="Box actions" onPress={() => dispatch({ type: "boxMenu", key })} />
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
            onPress={() => enabled && dispatch({ type: "startBox", key: m.box.key })}>
            <icon size={11} color="accent">{"play" as const}</icon>
            <text {...CALLOUT_MEDIUM}>Start Box</text>
          </row>
        )}
    </row>
  );
}
