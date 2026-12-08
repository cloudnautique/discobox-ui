// A box, open in the new shell: its header, scripted here, over the classic workspace (agent
// terminal and shells, or files, and the inspector), which Rust places under it
// (`ui::prototype_live`). Opened from a manager's worker, the header speaks of the worker.
import type { BoxItem, PrototypeModel } from "../model";
import { Btn, C, Dot, Hairline, Light, Pill, T, Tile, go } from "./kit";
import { boxAttention, boxRunning, initials, taskSub } from "./copy";

const PRIMARY: Record<string, string> = { start: "Start", stop: "Stop", restore: "Restore" };

function Chip(p: { children: string }) {
  return (
    <row h={20} px={7} center radius={5} fill={C.well} border={C.line} borderWidth={1}>
      <text size={11} color={C.ink2} noWrap>{p.children}</text>
    </row>
  );
}

export function BoxPage({ m }: { m: PrototypeModel }) {
  const open = m.openBox;
  const b: BoxItem | undefined = m.boxes.find((x) => x.key.box === open?.id);
  if (open === undefined || b === undefined) {
    return (
      <col w="full" px={24} py={16} gap={4} fill={C.window}>
        <text {...T.title}>Boxes</text>
        <text {...T.calloutSecondary}>Pick a box in the sidebar to open its terminal.</text>
      </col>
    );
  }
  const opened = m.openedTask;
  const task = opened !== undefined ? m.managers[opened[0]]?.tasks[opened[1]] : undefined;
  // The manager this box belongs to: the one it runs, or the one whose worker it is.
  const g = opened !== undefined ? m.managers[opened[0]] : m.managers.find((x) => x.boxId === b.key.box);
  const isManager = task === undefined && g !== undefined;
  const index = g !== undefined ? m.managers.indexOf(g) : -1;
  const title = task?.title ?? (isManager ? g.name : b.title);
  const tile = task !== undefined ? initials(task.boxName) : isManager ? initials(g.name) : initials(b.title);
  const primary = open.primary !== undefined ? PRIMARY[open.primary] ?? "" : "";
  return (
    <col w="full" fill={C.window}>
      <row w="full" px={20} py={12} gap={12} align="center">
        <Tile dark={task === undefined} size={34}>{tile}</Tile>
        <col gap={4} grow={1} minW={0}>
          <row gap={8} align="center">
            <Light state={boxAttention(b) ? "attention" : boxRunning(b) ? "done" : "idle"} />
            <text {...T.title} noWrap truncate>{title}</text>
            <Pill accent={boxAttention(b)}>{b.lifecycleTitle}</Pill>
          </row>
          <row gap={6} align="center">
            {task !== undefined && <text {...T.caption}>{`${taskSub(task)} · a worker of ${g?.name ?? ""}`}</text>}
            {isManager && <text {...T.caption}>{`Manager · ${g.repo ?? "no repository yet"}`}</text>}
            {task === undefined && !isManager && b.repository !== undefined && <Chip>{b.repository}</Chip>}
            {task === undefined && !isManager && b.branch !== undefined && <Chip>{b.branch}</Chip>}

          </row>
        </col>
        {g !== undefined && <Btn k="box-manager" small kind="ghost" onPress={go({ op: "openManager", index })}>{isManager ? "Manager page" : `Open ${g.name}`}</Btn>}
        <Btn k="box-files" small onPress={go({ op: "boxFiles" })}>{open.files ? "Terminal" : "Files"}</Btn>
        <Btn k="box-desktop" small disabled={!boxRunning(b) || open.desktopOpening || open.pending} onPress={go({ op: "boxDesktop" })}>
          {open.desktopOpening ? "Opening…" : "Desktop"}
        </Btn>
        <Btn k="box-inspector" small kind={open.inspector ? "secondary" : "ghost"} onPress={go({ op: "boxInspector" })}>
          {open.inspector ? "Hide details" : "Details"}
        </Btn>
        {primary !== "" && (
          <Btn k="box-primary" small kind={open.primary === "stop" ? "secondary" : "primary"}
            disabled={!open.primaryEnabled || open.pending} onPress={go({ op: "boxPrimary" })}>{primary}</Btn>
        )}
      </row>
      {open.pending && (
        <row w="full" px={20} pb={8} gap={8} align="center"><Dot color={C.accent} size={6} /><text {...T.caption}>Working on it…</text></row>
      )}
      <Hairline />
    </col>
  );
}
