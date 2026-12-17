// The Tasks page (Act 6, board 32), from src/ui/psycho/taskboard.rs; on screen it is *Tasks*. One
// card per manager that has tasks, then *Tasks without a manager*, then *Archived*. The search
// field is Rust's (`taskboard-search`); opening a task, the task menu and the computer switcher go
// through Rust.
import { send } from "../send";
import type { TaskGroup, TaskLine, TaskboardModel } from "../model";
import { Button, Link } from "../kit/buttons";
import { Card } from "../kit/cards";
import { Empty } from "../kit/empty";
import { Light, boxLight } from "../kit/indicators";
import { Hairline, TaskRow } from "../kit/rows";
import { Avatar } from "../kit/avatar";
import { Archived } from "./archived";

function Task(p: { t: TaskLine; computer: boolean; animate: boolean }) {
  const t = p.t;
  const b = t.item;
  const doing = p.computer ? `${t.doing} · ${b.computer}` : t.doing;
  return (
    <contextMenu menu="lead" host={b.key.host} box={b.key.box}>
      <TaskRow k={`taskboard-task-${b.key.host}-${b.key.box}`} label={`${b.name}, ${t.doing}`} name={b.name} doing={doing}
        strong={t.waiting} when={t.when} depth={t.depth} reachable={b.reachable}
        light={<Light state={t.waiting ? "attention" : boxLight(b)} animate={p.animate} />}
        agent={<Avatar agent={t.agent} name={b.harness ?? b.name} size={20} />}
        onPress={() => send.taskboard({ op: "open", key: b.key })} />
    </contextMenu>
  );
}

function Group(p: { g: TaskGroup; m: TaskboardModel }) {
  const g = p.g;
  const m = g.manager;
  const k = m !== undefined ? `${m.item.key.host}-${m.item.key.box}` : "unmanaged";
  const rows = g.tasks.map((t, i) => (
    <col key={`taskboard-row-${t.item.key.host}-${t.item.key.box}`} w="full">
      {i > 0 && <Hairline variant="indented" indent={14} />}
      <Task t={t} computer={p.m.showComputer} animate={p.m.animate} />
    </col>
  ));
  return (
    <col key={`taskboard-group-${k}`} w="full" gap={10}>
      <row w="full" h={28} gap={10} align="center">
        {m !== undefined && <Avatar avatar={m.item.avatar} size={24} />}
        <text size={14} weight={600} color="text" role="heading" noWrap>{m !== undefined ? m.item.name : "Tasks without a manager"}</text>
        {m?.next !== undefined && <text size={13} color="text-secondary" noWrap truncate minW={0}>{m.next}</text>}
        <box grow={1} />
        {m !== undefined && (
          <Link k={`taskboard-chat-${k}`} onPress={() => send.taskboard({ op: "openChat", key: m.item.key })}>Open chat</Link>
        )}
      </row>
      <Card variant="raised" pad={0} gap={0}>{rows}</Card>
    </col>
  );
}

function Head({ m }: { m: TaskboardModel }) {
  return (
    <row w="full" gap={12} align="start">
      <col grow={1} minW={0} gap={6}>
        <text size={26} weight={700} color="text" role="heading" label="Tasks">Tasks</text>
        {m.loaded && m.total > 0 && <text size={13} color="text-secondary" wrap>{m.sentence}</text>}
      </col>
      <row w={240} pt={2}><slot name="taskboard-search" /></row>
      {m.computer !== undefined && (
        <row pt={6}>
          <Button variant="menu" key="taskboard-computer" title={m.computer} onPress={() => send.taskboard({ op: "computerMenu" })} />
        </row>
      )}
      <row pt={4}>
        <Button variant="primary" key="taskboard-new" title="New task" onPress={() => send.taskboard({ op: "newTask" })} />
      </row>
    </row>
  );
}

function Nothing({ m }: { m: TaskboardModel }) {
  if (!m.loaded) return <Empty variant="centered" title="Loading tasks…" />;
  if (m.narrowed) {
    return (
      <Empty variant="centered" title="No matching tasks">
        <Button key="taskboard-clear" title="Clear filters" onPress={() => send.taskboard({ op: "clearFilters" })} />
        {m.scoped && <Button key="taskboard-show-all" title="Show all computers" onPress={() => send.boxes({ op: "showAllComputers" })} />}
      </Empty>
    );
  }
  return <Empty variant="centered" title="Tasks you start yourself show up here." />;
}

export function taskboard(_view: unknown, m: TaskboardModel) {
  // A search that only matches archived tasks shows those, without *No matching tasks*.
  const nothing = m.groups.length === 0 && !(m.narrowed && m.archived.rows.length > 0);
  return (
    <col key="taskboard" w="full" grow={1} minH={0} fill="canvas" align="center">
      <col key="taskboard-scroll" w="full" grow={1} minH={0} scrollY align="center" px={40} pt={28} pb={28}>
        <col w="full" maxW={1500} gap={22}>
          <Head m={m} />
          {nothing && <Nothing m={m} />}
          {m.groups.map((g) => <Group g={g} m={m} />)}
          <Archived k="taskboard" on="canvas" a={m.archived} fixed={m.narrowed}
            pickAll={() => send.taskboard({ op: "pickAllArchived" })} purge={() => send.taskboard({ op: "purgePicked" })} />
        </col>
      </col>
    </col>
  );
}
