// The task rail's task list: the lead's issue and pull request links and a card for each task
// box, from the workspace's task list model (src/ui/psycho/tasks.rs). Opening a task, the
// network services and the links go through Rust; copy is verbatim from the Rust view this
// replaced. The rail's frame and the task and network panes stay in Rust (src/ui/task_rail.rs).
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { TaskCard, TaskListModel, TaskWork } from "../model";
import { CALLOUT_SEMIBOLD, CAPTION, HEADLINE } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { Card } from "../kit/cards";
import { Hairline } from "../kit/rows";

function References({ work }: { work: TaskWork }) {
  return (
    <col gap={4}>
      <text {...CAPTION} wrap>{work.title ?? ""}</text>
      <row gap={10} w="full" align="center">
        {work.links.map((link) => <Link variant="caption" onPress={() => dispatch({ type: "openTaskLink", url: link.url })}>{link.label}</Link>)}
      </row>
    </col>
  );
}

function TaskEntry(p: { task: TaskCard; animate: boolean }) {
  const { task } = p;
  return (
    <Card variant="action" key={`work.task.${task.key.box}`} label={task.title} disabled={task.current}
      onPress={() => dispatch({ type: "openTask", key: task.key })}>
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
  if (m.count === 0) items.push(<text {...CAPTION} wrap>No child boxes reported.</text>);
  return (
    <col key="task-rail" minW={0} minH={0} fill="surface">
      <col h="full" minH={0}>
        <row w="full" pad={12} gap={8} align="center">
          <col gap={4} minW={0} grow={1}>
            <text {...HEADLINE} maxLines={2}>{`Tasks · ${m.count}`}</text>
            <text {...CAPTION} wrap>{m.lead}</text>
          </col>
          <Button key="task-services" title="Services" onPress={() => dispatch({ type: "toggleTaskServices" })} />
        </row>
        <Hairline />
        <col w="full" grow={1} minH={0} scrollY>
          <col w="full" pad={12} gap={10}>{items}</col>
        </col>
      </col>
    </col>
  );
}
