// The Pool resources sheet: the pool's health, metrics and every non-archived box on it, and the
// Stop and Clear Caches confirmations. Rust builds the model (src/ui/psycho/pool.rs), keeps the
// modal sheet around it, the pool and sort menus, and the Network & Trust page with its text
// fields. Copy is verbatim from the Rust view this replaced.
import { dispatch } from "@app";
import type { Child, Color } from "@rune/ui";
import type { PoolBox, PoolConfirmModel, PoolHealth, PoolModel, PoolSheetModel } from "../model";
import { CALLOUT, CALLOUT_SEMIBOLD, CAPTION, Label } from "../kit/text";
import { Button } from "../kit/buttons";
import { Note } from "../kit/notes";
import { Hairline } from "../kit/rows";

const NOTE = { ...CAPTION, wrap: true } as const;
const CACHE_NOTE =
  "Cache free space is unavailable. A separate cache disk can fill up while the data disk has space.";

function StatusLine({ name, value }: { name: string; value: string }) {
  return (
    <row gap={12}>
      <text {...NOTE} grow={1}>{name}</text>
      <text {...CAPTION} color="text" wrap selectable>{value}</text>
    </row>
  );
}

function Metric({ title, value, capacity }: { title: string; value: string; capacity: string }) {
  return (
    <col grow={1} pad={12} gap={3} fill="chrome" radius={6} border="border" borderWidth={1}>
      <Note variant="caption">{title}</Note>
      <text size={15} weight="semibold" color="text">{value}</text>
      <Note variant="caption">{capacity === "—" ? "Capacity unavailable" : `of ${capacity}`}</Note>
    </col>
  );
}

const HEALTH: Record<PoolHealth, [string, Color]> = {
  unknown: ["Unknown", "text-secondary"],
  healthy: ["Healthy", "success"],
  stale: ["Stale", "warning"],
  warning: ["Warning", "warning"],
  blocked: ["Blocked", "danger"],
};

function BoxRow({ b }: { b: PoolBox }) {
  const label = b.lead === undefined ? b.title : `${b.title}, lead ${b.lead}`;
  return (
    <semantics checked={b.selected}>
      <col key={`pool-box-${b.id}`} gap={6} pad={10} fill={b.selected ? "selection" : "chrome"} radius={6}
        role="checkbox" label={label} focusable={b.running} disabled={!b.running}
        onPress={() => dispatch({ type: "togglePoolBox", id: b.id })}>
        <row gap={8} align="center">
          <text {...CALLOUT_SEMIBOLD} truncate grow={1}>{b.title}</text>
          <text {...CAPTION} truncate w={166}>{b.lead ?? "—"}</text>
          <text {...NOTE} w={85}>{b.cpu}</text>
          <text {...NOTE} w={85}>{b.memory}</text>
          <text {...NOTE} w={85}>{b.disk}</text>
        </row>
        {b.details !== undefined && [
          b.details.age !== undefined && <Note variant="caption">{`CPU and memory measured ${b.details.age} ago`}</Note>,
          <Note variant="caption">{`Sources ${b.details.sources}  ·  Workspace data ${b.details.data}  ·  Resident memory ${b.details.resident}`}</Note>,
          b.details.processes.map((p) => <StatusLine name={p.name} value={`${p.cpu}  ·  ${p.memory}`} />),
        ]}
      </col>
    </semantics>
  );
}

function Inventory({ m, pool, tail }: { m: PoolSheetModel; pool: PoolModel; tail: Child }) {
  const ready = m.current && !m.busy;
  const [healthName, tint] = HEALTH[pool.health];
  return (
    <col w="full" gap={11}>
      <row gap={8} align="center">
        <Button key="select-pool" title={`Pool · ${pool.label}…`} disabled={!ready}
          onPress={() => dispatch({ type: "poolMenu" })} />
        <Button key="pool-network" title="Network & Trust…" disabled={!ready}
          onPress={() => dispatch({ type: "poolNetwork" })} />
        <spacer />
        <Button key="pool-sort" title={`Sort by ${m.sort}…`} onPress={() => dispatch({ type: "poolSortMenu" })} />
        {pool.platform !== undefined && <Note variant="caption">{pool.platform}</Note>}
      </row>
      <col gap={4}>
        <text {...CALLOUT_SEMIBOLD} color={tint}>{healthName}</text>
        <Note variant="caption">{pool.healthMessage}</Note>
      </col>
      <row gap={8}>
        <Metric title="CPU" value={pool.cpu} capacity={pool.cpuCapacity} />
        <Metric title="Memory" value={pool.memory} capacity={pool.memoryCapacity} />
        <Metric title="Data disk available" value={pool.diskFree} capacity={pool.diskCapacity} />
      </row>
      {pool.storage !== undefined &&
        <Note variant="caption">{`Workspace data ${pool.storage.data}  ·  Cache ${pool.storage.cache}  ·  Build storage ${pool.storage.build}`}</Note>}
      {pool.storage?.age !== undefined &&
        <Note variant="caption">{`Storage breakdown measured ${pool.storage.age} ago; updates less often than CPU and memory.`}</Note>}
      <Note variant="caption">{CACHE_NOTE}</Note>
      <Label variant="strong">{pool.boxes.length === 0 ? "Tasks in this pool" : `Tasks in this pool · ${pool.boxes.length}`}</Label>
      {pool.boxes.length === 0 ? <Note variant="caption">No tasks in this pool.</Note> : [
        <row gap={8} px={10}>
          <text {...CALLOUT_SEMIBOLD} grow={1}>Task</text>
          <text {...NOTE} w={166}>Lead</text>
          <text {...NOTE} w={85}>CPU</text>
          <text {...NOTE} w={85}>Memory</text>
          <text {...NOTE} w={85}>Disk</text>
        </row>,
        // The list scrolls on its own, so the controls above and the buttons below stay in view.
        <col key="pool-box-list" w="full" gap={6}
          {...(pool.listMax !== undefined ? { maxH: pool.listMax, scrollY: true } : {})}>
          {pool.boxes.map((b) => <BoxRow b={b} />)}
        </col>,
        pool.listMax !== undefined
          ? <Note variant="caption">{`Showing ${pool.rowsFit} of ${pool.boxes.length} tasks. Scroll the list to see the rest.`}</Note>
          : pool.rowsFit < pool.boxes.length &&
            <Note variant="caption">{`${pool.boxes.length} tasks in this pool. Scroll this window to see them all.`}</Note>,
      ]}
      {pool.unplaced > 0 && <Note variant="caption">{`${pool.unplaced} tasks have no reported pool.`}</Note>}
      {m.demo && (
        <row gap={8}>
          <Button key="pool-stop" title="Stop Selected…" disabled={!ready || !pool.canStop}
            onPress={() => dispatch({ type: "reviewPoolStop" })} />
          <Button key="pool-clear" title="Clear Caches…" disabled={!ready}
            onPress={() => dispatch({ type: "reviewPoolClear" })} />
        </row>
      )}
      {tail}
    </col>
  );
}

function Confirmation({ c, tail }: { c: PoolConfirmModel; tail: Child }) {
  return (
    <col w="full" gap={8}>
      <Note variant="caption">{c.clear
        ? "Every running task on this pool will stop, including tasks started by another client while this window is open."
        : "Stop the selected demo tasks."}</Note>
      {c.boxes.map((title) => <Label variant="strong">{title}</Label>)}
      {c.clear && [
        <Note variant="caption">Removes shared package and tool caches, Docker build caches, proxy downloads, and images pushed to the pool registry. Pushed images must be pushed again.</Note>,
        <Label variant="strong">Workspaces, source files, configuration, and secrets are kept. Tasks are not restarted automatically.</Label>,
      ]}
      {tail}
    </col>
  );
}

function confirmTitle(c: PoolConfirmModel): [string, string] {
  if (!c.clear) return ["Stop selected tasks?", "Stop Tasks"];
  return ["Clear pool caches?", c.boxes.length > 0 ? "Stop Tasks & Clear Caches" : "Clear Caches"];
}

export function poolResources(_view: unknown, m: PoolSheetModel) {
  const c = m.confirm;
  const [title, action] = c !== undefined ? confirmTitle(c) : ["Pool resources", ""];
  const reconnected = m.error === undefined && !m.current
    ? <Note variant="caption">The computer reconnected. Reopen this view to continue.</Note> : null;
  // Rust's order: a notice goes above the page, the reconnect note at the end of the outermost
  // column, and an error above everything.
  const page = (tail: Child) => c !== undefined ? <Confirmation c={c} tail={tail} />
    : m.pool !== undefined ? <Inventory m={m} pool={m.pool} tail={tail} />
    : <col w="full" gap={11}><Note variant="caption">{m.busy ? "Reading stored pool reports…" : "No pools reported."}</Note>{tail}</col>;
  let content = m.notice !== undefined
    ? <col w="full" gap={8}><Note variant="caption">{m.notice}</Note>{page(null)}{reconnected}</col>
    : page(reconnected);
  if (m.error !== undefined) {
    content = <col w="full" gap={8}><text {...CALLOUT} color="warning" wrap selectable>{m.error}</text>{content}</col>;
  }
  const subtitle = c !== undefined && m.pool !== undefined ? `${m.computer} · ${m.pool.label}` : m.computer;
  return (
    <col>
      <row pad={24} gap={12} align="center">
        <row w={36} h={36} center radius={10} fill="selection">
          <icon size={18} color="accent">{"monitor" as const}</icon>
        </row>
        <col gap={4} minW={0}>
          <text size={15} weight="semibold" color="text">{title}</text>
          <text {...CAPTION}>{subtitle}</text>
        </col>
      </row>
      <Hairline />
      <col pad={24} gap={12}>
        {/* A column, with content that doesn't shrink to it: a box around a shrunk child has nothing
            to scroll, which hid every row past the third. */}
        <col key="pool-body" w="full" maxH={c !== undefined ? 260 : m.bodyMax} scrollY>
          <col w="full" shrink={false}>{content}</col>
        </col>
      </col>
      <Hairline />
      <row px={24} py={16} gap={12} align="center" fill="chrome">
        <row w="full" gap={8} align="center">
          <Button key="pool-close" title={c !== undefined ? "Cancel" : "Close"} disabled={m.busy}
            onPress={() => dispatch({ type: "closePool" })} />
          <spacer />
          {m.busy && <spinner size={14} />}
          {c !== undefined
            ? <Button variant="prominent" key="pool-confirm" title={action} disabled={!m.current}
                onPress={() => dispatch({ type: "commitPool" })} />
            : <Button key="pool-reload" title="Refresh" disabled={m.busy || !m.current}
                onPress={() => dispatch({ type: "refreshPool" })} />}
        </row>
      </row>
    </col>
  );
}
