// The sidebar's box list: sections, groups and box rows, from the `boxes` and `connections`
// areas (src/ui/psycho/boxes.rs, connections.rs). Selection, the box menu and box actions go
// through Rust; copy is verbatim from the Rust view this replaced.
import { dispatch } from "@app";
import type { IconName, UiEvent } from "@rune/ui";
import type { BoxItem, BoxListModel, BoxRow, GroupKind } from "../model";
import { Button, CALLOUT, CALLOUT_MEDIUM, CAPTION } from "../widgets";

const GROUP_ICONS: Record<GroupKind, IconName> = {
  repository: "folder",
  parent: "folder",
  harness: "terminal",
  state: "circle",
  tag: "tag",
  none: "folder",
};

function Section({ title }: { title: string }) {
  return <text {...CAPTION} weight="semibold" color="text-tertiary" px={4} pt={8} pb={3}>{title}</text>;
}

function Group({ name, kind, count, collapsed }: { name: string; kind: GroupKind; count: number; collapsed: boolean }) {
  const slash = name.lastIndexOf("/");
  // "owner / repo", the repository in bold.
  const label =
    kind === "repository" && slash >= 0 ? (
      <row grow={1} minW={0}>
        <text {...CAPTION} truncate>{`${name.slice(0, slash)} / `}</text>
        <text {...CAPTION} weight="semibold" truncate>{name.slice(slash + 1)}</text>
      </row>
    ) : (
      <row grow={1} minW={0}>
        <text {...CAPTION} weight="semibold" truncate>{name}</text>
      </row>
    );
  const chevron: IconName = collapsed ? "chevron-right" : "chevron-down";
  return (
    <semantics expanded={!collapsed}>
      <row key={`group-${name}`} w="full" pt={10} pb={5} px={4} gap={6} align="center" cursor="pointer"
        role="button" label={`${name}, ${count} boxes`} onPress={() => dispatch({ type: "toggleGroup", name })}>
        <icon size={10} color="text-tertiary">{chevron}</icon>
        <icon size={12} color="text-secondary">{GROUP_ICONS[kind]}</icon>
        {label}
        <text size={10} color="text-tertiary">{count}</text>
      </row>
    </semantics>
  );
}

function Badges({ item }: { item: BoxItem }) {
  if (item.warning === undefined && item.repair === undefined && item.upgrade === undefined) {
    return null;
  }
  const repairIcon: IconName = item.repair?.needed === true ? "repair-filled" : "repair";
  return (
    <row gap={7} align="center">
      {item.warning !== undefined && (
        <semantics description={item.warning}>
          <box role="img" label="Running with a warning" help={`Running with a warning: ${item.warning}`}>
            <icon size={13} color="warning">{"alert" as const}</icon>
          </box>
        </semantics>
      )}
      {item.repair !== undefined && (
        <semantics description={item.repair.tooltip}>
          <box key="box.maintenance.repair" role="img" label={item.repair.needed ? "Needs repair" : "Repair in progress"}
            help={item.repair.tooltip}>
            <icon size={13} color={item.repair.needed ? "danger" : "warning"}>{repairIcon}</icon>
          </box>
        </semantics>
      )}
      {item.upgrade !== undefined && (
        <semantics description={item.upgrade}>
          <box key="box.maintenance.upgrade" role="img" label="Upgrade available" help={item.upgrade}>
            <icon size={13} color="accent">{"upgrade" as const}</icon>
          </box>
        </semantics>
      )}
    </row>
  );
}

function BoxRowView(p: { item: BoxItem; depth: number; showComputer: boolean; animate: boolean }) {
  const { item } = p;
  const detail: string[] = [];
  if (item.pending !== undefined) {
    detail.push("Working…");
  } else if (item.error !== undefined) {
    detail.push(item.error);
  } else {
    detail.push(item.lifecycleTitle);
    if (item.branch !== undefined) detail.push(item.branch);
  }
  if (p.showComputer) detail.push(item.computer);
  const select = (e: UiEvent) =>
    dispatch({ type: "selectBox", key: item.key, shift: e.shift === true, add: e.mod === true });
  return (
    <contextMenu menu="box" host={item.key.host} box={item.key.box}>
      <semantics role="option" checked={item.selected}>
        <row key={`box-${item.key.host}-${item.key.box}`} w="full" pl={4 + Math.min(p.depth, 5) * 12} pr={6} py={5}
          gap={3} radius={6} opacity={item.reachable ? 1 : 0.6} fill={item.selected ? "selection" : undefined}
          hover={item.selected ? "selection" : "hover"} cursor="pointer"
          label={`${item.title}, ${item.lifecycleTitle}`} onPress={select}>
          <statusLight light={item.light} working={item.working} animate={p.animate} />
          <col grow={1} minW={0} gap={2}>
            <row w="full" gap={7} align="center">
              <text {...CALLOUT_MEDIUM} maxLines={2} grow={1} minW={0}>{item.title}</text>
              <Badges item={item} />
            </row>
            <text {...CAPTION} color={item.light === "error" ? "activity-failure" : "text-secondary"} truncate>
              {detail.join(" · ")}
            </text>
          </col>
        </row>
      </semantics>
    </contextMenu>
  );
}

function Empty({ m }: { m: BoxListModel }) {
  const { boxes, connections } = m;
  if (!boxes.loaded) {
    return (
      <col w="full" pad={16} gap={8} center>
        <text {...CALLOUT} color="text-secondary" maxLines={4}>{connections.scopeError ?? "Loading boxes…"}</text>
      </col>
    );
  }
  const filtered = boxes.filter !== "all" || boxes.tagFilters.length > 0;
  const scoped = connections.scope !== undefined && connections.computers.length > 1;
  return (
    <col w="full" pad={16} gap={8} center>
      <text {...CALLOUT} color="text-secondary" maxLines={4}>No matching boxes</text>
      {filtered && <Button key="clear-filters" title="Clear filters" onPress={() => dispatch({ type: "clearFilters" })} />}
      {scoped && <Button key="show-all" title="Show all computers" onPress={() => dispatch({ type: "setScope" })} />}
    </col>
  );
}

function Row(p: { row: BoxRow; m: BoxListModel }) {
  const { row } = p;
  switch (row.row) {
    case "section":
      return <Section title={row.title} />;
    case "group":
      return <Group name={row.name} kind={row.kind} count={row.count} collapsed={row.collapsed} />;
    case "box":
      return <BoxRowView item={row.item} depth={row.depth} showComputer={p.m.boxes.showComputer} animate={p.m.animateLights} />;
  }
}

function rowKey(row: BoxRow, index: number): string {
  switch (row.row) {
    case "section":
      return `section-${index}`;
    case "group":
      return `group-${row.name}`;
    case "box":
      return `box-${row.item.key.host}-${row.item.key.box}`;
  }
}

// The app renders this view only when its model changed, so each render's rows are new.
let renders = 0;

export function boxList(_view: unknown, m: BoxListModel) {
  const rows = m.boxes.rows;
  renders += 1;
  return (
    <col w="full" grow={1} minH={0}>
      {(!m.boxes.loaded || rows.length === 0) && <Empty m={m} />}
      <virtualList key="box-list" px={7} pb={8} gap={1} role="list" label="Boxes" grow={1} minH={0}
        count={m.boxes.loaded ? rows.length : 0} estimatedRowHeight={44} version={renders}
        rowKey={(i) => rowKey(rows[i]!, i)} renderRow={(i) => <Row row={rows[i]!} m={m} />} />
    </col>
  );
}
