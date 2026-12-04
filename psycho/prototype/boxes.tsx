// A box, open in the new shell: its header, scripted here, over the classic workspace (agent
// terminal and shells, or files, and the inspector), which Rust places under it
// (`ui::prototype_live`). Opened from a manager's worker, the header speaks of the worker.
import type { BoxModel, PrototypeModel } from "../model";
import { Btn, C, Dot, Hairline, Light, Pill, T, Tile, go } from "./kit";
import { initials, taskSub } from "./copy";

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
  const b: BoxModel | undefined = m.boxes.find((x) => x.id === open?.id);
  if (open === undefined || b === undefined) {
    return (
      <col w="full" px={24} py={16} gap={4} fill={C.window}>
        <text {...T.title}>Boxes</text>
        <text {...T.calloutSecondary}>Pick a box in the sidebar to open its terminal.</text>
      </col>
    );
  }
  const g = m.manager;
  const task = m.openedTask !== undefined ? g?.tasks[m.openedTask] : undefined;
  const isManager = task === undefined && g !== undefined && b.id === m.managerBox;
  const title = task?.title ?? (isManager ? g.name : b.title);
  const tile = task !== undefined ? initials(task.boxName) : isManager ? initials(g.name) : initials(b.title);
  const primary = open.primary !== undefined ? PRIMARY[open.primary] ?? "" : "";
  return (
    <col w="full" fill={C.window}>
      <row w="full" px={20} py={12} gap={12} align="center">
        <Tile dark={task === undefined} size={34}>{tile}</Tile>
        <col gap={4} grow={1} minW={0}>
          <row gap={8} align="center">
            <Light state={b.attention ? "attention" : b.running ? "done" : "idle"} />
            <text {...T.title} noWrap truncate>{title}</text>
            <Pill accent={b.attention}>{b.status}</Pill>
          </row>
          <row gap={6} align="center">
            {task !== undefined && <text {...T.caption}>{`${taskSub(task)} · a worker of ${g?.name ?? ""}`}</text>}
            {isManager && <text {...T.caption}>{`Manager · ${g.repo ?? "no repository yet"}`}</text>}
            {task === undefined && !isManager && b.repo !== undefined && <Chip>{b.repo}</Chip>}
            {task === undefined && !isManager && b.branch !== undefined && <Chip>{b.branch}</Chip>}
            {(task !== undefined || isManager) && <text {...T.caption} color={C.ink3}>{`· demo box “${b.title}”`}</text>}
          </row>
        </col>
        {isManager && <Btn k="box-manager" small kind="ghost" onPress={go({ op: "nav", screen: "manager" })}>Manager page</Btn>}
        <Btn k="box-files" small onPress={go({ op: "boxFiles" })}>{open.files ? "Terminal" : "Files"}</Btn>
        <Btn k="box-desktop" small disabled={!b.running || open.desktopOpening || open.pending} onPress={go({ op: "boxDesktop" })}>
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
