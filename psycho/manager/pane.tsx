// The pane beside a manager's chat (Act 6, §2; boards 18, 20, 21), from src/ui/psycho/pane.rs:
// Summary, or the manager or one of its tasks under tabs. What Rust draws (a terminal, files, a
// task's tab) is the `pane-body` slot.
import { send } from "../send";
import type { ManagerPaneTab, PaneHead, PaneModel, Summary, TaskTab } from "../model";
import { T } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { Light, boxLight } from "../kit/indicators";
import { Avatar } from "../kit/avatar";
import { TabBar, type TabItem } from "../kit/tabs";
import { BoxFacts, Tags } from "../inspector/facts";
import { Services } from "../inspector/services";

const MANAGER_TABS: TabItem<ManagerPaneTab>[] = [
  { id: "terminal", title: "Terminal", icon: "terminal" }, { id: "files", title: "Files", icon: "file" },
  { id: "services", title: "Services", icon: "services" }, { id: "details", title: "Details", icon: "package" },
];
const TASK_TABS: TabItem<TaskTab>[] = [
  { id: "activity", title: "Activity", icon: "activity" }, { id: "terminal", title: "Terminal", icon: "terminal" },
  { id: "files", title: "Files", icon: "file" }, { id: "services", title: "Services", icon: "services" },
  { id: "changes", title: "Changes", icon: "branch" },
];

function Close({ label }: { label: string }) {
  return <Button variant="icon" key="pane-close" glyph="x" help={label} onPress={() => send.pane({ op: "close" })} />;
}

/** A section of Summary: a heading, then its lines. */
function Part(p: { title: string; children?: unknown }) {
  return (
    <col w="full" gap={8} role="group" label={p.title}>
      <text size={13} weight={600} color="text" role="heading" label={p.title}>{p.title}</text>
      {p.children as never}
    </col>
  );
}

function SummaryView({ s, covers, animate }: { s: Summary; covers: boolean; animate: boolean }) {
  return (
    <col key="pane-summary" w="full" h="full" gap={26} px={18} pt={18} pb={18} scrollY role="region" label="Summary">
      {covers && <row w="full" justify="end"><Close label="Hide the pane" /></row>}
      {s.tasks.length > 0 && (
        <Part title="Tasks">
          <col w="full" gap={2}>
            {s.tasks.map((t) => {
              const b = t.item;
              return (
                <row key={`pane-task-${b.key.host}-${b.key.box}`} w="full" h={30} px={4} gap={9} align="center" radius={6} role="button"
                  label={[b.name, t.when].filter((x) => x !== "").join(", ")} focusable cursor="pointer" hover="hover"
                  onPress={() => send.pane({ op: "openTask", key: b.key })}>
                  <Light state={boxLight(b)} animate={animate} />
                  <text size={13} color="text" grow={1} minW={0} noWrap truncate>{b.name}</text>
                  <text {...T.caption} noWrap>{t.when}</text>
                </row>
              );
            })}
          </col>
        </Part>
      )}
      {(s.scheduled.length > 0 || s.scheduledUnreadable) && (
        <Part title="Scheduled">
          {s.scheduledUnreadable && <text {...T.caption} wrap>Can’t read its schedule</text>}
          {s.scheduled.map((r, i) => (
            <col key={`pane-scheduled-${i}`} w="full" gap={1}>
              <text size={13} color="text" wrap>{r.title}</text>
              <text {...T.caption} color={r.due ? "warning" : "text-secondary"} noWrap>{r.when}</text>
            </col>
          ))}
          {s.more > 0 && <row><Link k="pane-scheduled-more" onPress={() => send.pane({ op: "moreScheduled" })}>{`${s.more} more`}</Link></row>}
        </Part>
      )}
      {s.report !== undefined && (
        <Part title="Latest report">
          <col key="pane-report" w="full" gap={1} radius={6} role="button" label={`${s.report.title}, ${s.report.when}`} focusable cursor="pointer"
            hover="hover" onPress={() => send.pane({ op: "openReport", path: s.report!.path })}>
            <text size={13} color="text" wrap>{s.report.title}</text>
            {s.report.when !== "" && <text {...T.caption} noWrap>{s.report.when}</text>}
          </col>
        </Part>
      )}
      {s.repository !== undefined && (
        <Part title="Repository">
          <col w="full" gap={1}>
            <text size={13} color="text" wrap selectable>{s.repository.name}</text>
            {s.repository.branch !== undefined && <text {...T.caption} noWrap>{s.repository.branch}</text>}
          </col>
        </Part>
      )}
    </col>
  );
}

function Head({ h }: { h: PaneHead }) {
  const b = h.item;
  return (
    <row w="full" gap={10} align="center">
      <Avatar avatar={b.avatar} size={30} />
      <col grow={1} minW={0} gap={1}>
        <row key="pane-switch" gap={5} align="center" role="button" label={`${b.name}. Switch to the manager or one of its tasks`} focusable
          cursor="pointer" onPress={() => send.pane({ op: "switch" })}>
          <text size={14} weight={600} color="text" noWrap truncate>{b.name}</text>
          <icon size={11} color="text-secondary">{"chevron-down" as const}</icon>
        </row>
        <text {...T.caption} noWrap truncate>{h.sub}</text>
      </col>
      {h.start && <Button key={`pane-start-${b.key.host}-${b.key.box}`} variant="secondary" title="Start" onPress={() => send.pane({ op: "startTask", key: b.key })} />}
      <Close label="Back to the summary" />
    </row>
  );
}

export function managerPane(_view: unknown, m: PaneModel) {
  if (m.shows === "summary" || m.head === undefined) {
    return m.summary !== undefined ? <SummaryView s={m.summary} covers={m.covers} animate={m.animate} /> : <col />;
  }
  const h = m.head;
  const tabs = m.shows === "manager"
    ? <TabBar k="pane-tab" label={h.item.name} tabs={MANAGER_TABS} on={m.managerTab ?? "terminal"} onPick={(tab) => send.pane({ op: "manager", tab })} />
    : <TabBar k="pane-tab" label={h.item.name} tabs={TASK_TABS} compact on={m.taskTab ?? "activity"} onPick={(tab) => send.pane({ op: "taskTab", key: h.item.key, tab })} />;
  const d = m.details;
  return (
    <col key={`pane-${m.shows}`} w="full" h="full" gap={12} pt={14} role="region" label={h.item.name}>
      <col w="full" px={16} gap={12}>
        <Head h={h} />
        <row w="full">{tabs}</row>
      </col>
      {d !== undefined && m.managerTab === "details" && (
        <col w="full" grow={1} minH={0} px={16} pb={16} gap={13} scrollY>
          <BoxFacts facts={d.facts} description={d.description} heading={false} />
          <Tags tags={d.tags} />
        </col>
      )}
      {d !== undefined && m.managerTab === "services" && (
        <col w="full" grow={1} minH={0} px={16} pb={16} scrollY><Services m={d.services} /></col>
      )}
      {d === undefined && <col w="full" grow={1} minH={0}><slot name="pane-body" /></col>}
    </col>
  );
}
