// The task rail (src/ui/task_rail.rs): the lead's issue and pull request links and a card for each
// task box, and the header over an open task. What a task shows (its terminal, files, changes) is
// drawn by Rust under that header. Models come from src/ui/psycho/tasks.rs.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { TaskCard, TaskHeaderModel, TaskListModel, TasksAction, TaskTab, TaskWork } from "../model";
import { CALLOUT_SEMIBOLD, CAPTION, HEADLINE } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { Card } from "../kit/cards";
import { Hairline } from "../kit/rows";
import { TabBar, type TabItem } from "../kit/tabs";

const send = (action: TasksAction) => dispatch({ type: "tasks", action });

const TABS: TabItem<TaskTab>[] = [
  { id: "terminal", title: "Terminal", icon: "terminal" }, { id: "files", title: "Files", icon: "file" },
  { id: "changes", title: "Changes", icon: "branch" }, { id: "services", title: "Services", icon: "services" },
];

/** The rail's own two buttons, at the end of its header. */
function Frame() {
  return (
    <row gap={2} align="center">
      <Button variant="icon" key="tasks-maximize" glyph="maximize" help="Maximize agent" onPress={() => send({ op: "maximize" })} />
      <Button variant="icon" key="tasks-close" glyph="x" help="Hide tasks" onPress={() => send({ op: "close" })} />
    </row>
  );
}

function References({ work }: { work: TaskWork }) {
  return (
    <col gap={4}>
      <text {...CAPTION} wrap>{work.title ?? ""}</text>
      <row gap={10} w="full" align="center">
        {work.links.map((link) => <Link variant="caption" onPress={() => send({ op: "link", url: link.url })}>{link.label}</Link>)}
      </row>
    </col>
  );
}

function TaskEntry(p: { task: TaskCard; animate: boolean }) {
  const { task } = p;
  return (
    <Card variant="action" key={`work.task.${task.key.box}`} label={task.title} disabled={task.current}
      onPress={() => send({ op: "open", key: task.key })}>
      <row w="full" gap={6} align="center">
        <statusLight light={task.light} working={task.working} animate={p.animate} />
        <text {...CALLOUT_SEMIBOLD} maxLines={2} grow={1}>{task.title}</text>
        <icon size={12} color="text-secondary">{task.current ? ("check" as const) : ("chevron-right" as const)}</icon>
      </row>
      <text {...CAPTION} wrap>{task.note}</text>
      {task.activity !== undefined && <text {...CAPTION} color="text" maxLines={3}>{task.activity}</text>}
    </Card>
  );
}

export function taskList(_view: unknown, m: TaskListModel) {
  const items: Child[] = [];
  for (const work of m.work) {
    if (work.title !== undefined) items.push(<References work={work} />);
    for (const task of work.tasks) items.push(<TaskEntry task={task} animate={m.animateLights} />);
  }
  if (m.count === 0) items.push(<text {...CAPTION} wrap>No child tasks reported.</text>);
  return (
    <col key="task-list" w="full" grow={1} minW={0} minH={0}>
      <row w="full" pad={12} gap={8} align="center">
        <col gap={4} minW={0} grow={1}>
          <text {...HEADLINE} maxLines={2} role="heading" label={`Tasks · ${m.count}`}>{`Tasks · ${m.count}`}</text>
          <text {...CAPTION} noWrap truncate>{m.lead}</text>
        </col>
        <Frame />
      </row>
      <Hairline />
      <col w="full" grow={1} minH={0} scrollY>
        <col w="full" pad={12} gap={10}>{items}</col>
      </col>
    </col>
  );
}

export function taskHeader(_view: unknown, m: TaskHeaderModel) {
  const { start, review } = m;
  return (
    <col w="full" key="task-header">
      <col w="full" px={10} py={8} gap={8}>
        <row w="full" gap={8} align="center">
          <Button key="task-back" title="Tasks" onPress={() => send({ op: "back" })} />
          <text {...HEADLINE} maxLines={2} grow={1} minW={0} role="heading" label={m.title}>{m.title}</text>
          {start !== undefined && <Button key={`start-task${start.bind}`} title="Start Task" disabled={!start.enabled} onPress={() => send({ op: "start", key: m.key })} />}
          <Button variant="icon" key="reload-task" glyph="refresh" help="Reload task" onPress={() => send({ op: "reload" })} />
          <Frame />
        </row>
        {review !== undefined && (
          <row><Button key={`task-review-approvals${review.bind}`} title={`Review approvals (${review.count})`} onPress={() => send({ op: "review", key: m.key })} /></row>
        )}
        <row w="full"><TabBar k="task-view" label="Task" tabs={TABS} on={m.tab} onPick={(tab) => send({ op: "tab", tab })} /></row>
      </col>
      <Hairline />
    </col>
  );
}
