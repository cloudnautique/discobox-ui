// The new shell's sidebar (nav B, docs/design/new-shell/SPEC.md §1): Home and Work on top; a tree of what
// needs you (approvals as rows you review), your managers with the workers under each, and every
// other box; then Setup as three icons at the bottom: Harnesses (with where harnesses stand),
// Credentials and Settings. Selection, the box menu and approvals go through Rust (`ShellSidebarModel`
// in src/ui/psycho/shell.rs).
import { dispatch } from "@app";
import type { UiEvent } from "@rune/ui";
import type { Child } from "@rune/ui";
import type { ArchivedRow, ArchivedSection, BoxItem, BulkBar, ManagerRow, Need, ShellSidebarModel, TreeBox, UsageCard } from "../model";
import { Label, T } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { SelectionBar } from "../kit/cards";
import { Badge, Dot, Light, boxAttention, boxRunning } from "../kit/indicators";
import { Empty } from "../kit/empty";
import { Hairline, NavRow, SectionHeader, SelectableRow } from "../kit/rows";
import { Avatar } from "../kit/avatar";
import { UsageAgentRow, UsageRestLine } from "../kit/usage";
import { Find, Group, NoMatch } from "./find";

type LightState = "attention" | "working" | "done" | "idle";

function lightOf(b: BoxItem): LightState {
  if (b.working) return "working";
  return boxAttention(b) ? "attention" : boxRunning(b) ? "done" : "idle";
}

/** The line under a row's title: what needs doing, else where it is. */
function sub(b: BoxItem, computer: boolean): string {
  if (b.pending !== undefined) return "Working on it…";
  const first = b.thisBox ? `This box · ${b.lifecycleTitle}` : b.lifecycleTitle;
  if (boxAttention(b)) return computer ? `${first} · ${b.computer}` : first;
  const where = [b.repository, b.branch, computer ? b.computer : undefined].filter((x) => x !== undefined).join(" · ");
  return where !== "" ? `${first} · ${where}` : first;
}

function Home(p: { selected: boolean }) {
  return <NavRow k="nav-home" icon="home" label="Home" selected={p.selected} onPress={() => dispatch({ type: "shell", action: { what: "home" } })} />;
}

/** One row of the trees. A manager has its avatar and a status line; a worker or a box has its
 * 7 px light, its name and the line under it. */
function SidebarBox(p: { box: BoxItem; depth: number; animate: boolean; computer: boolean; k?: string }) {
  const b = p.box;
  const manager = b.avatar.kind === "manager";
  const select = (e: UiEvent) => dispatch({ type: "selectBox", key: b.key, shift: e.shift === true, add: e.mod === true });
  return (
    <contextMenu menu="box" host={b.key.host} box={b.key.box}>
      <SelectableRow variant="sidebar" key={p.k ?? `side-box-${b.key.host}-${b.key.box}`} selected={b.selected}
        depth={p.depth} manager={manager} reachable={b.reachable} label={`${b.name}, ${b.lifecycleTitle}`} onPress={select}>
        {manager ? <Avatar avatar={b.avatar} size={26} /> : <row w={12} center><Light state={lightOf(b)} animate={p.animate} /></row>}
        <col gap={1} grow={1} minW={0}>
          <text size={manager ? 13 : 12.5} weight={500} color="text" noWrap truncate>{b.name}</text>
          <text {...T.caption} noWrap truncate>{sub(b, p.computer)}</text>
        </col>
        {manager && lightOf(b) !== "idle" && <Light state={lightOf(b)} animate={p.animate} />}
      </SelectableRow>
    </contextMenu>
  );
}

/** A section whose header collapses it: a chevron, the title, and, collapsed, the count and a dot
 *  when something inside needs you. The header is a button, so the keyboard reaches it. `fixed`
 *  (while a search or filter narrows the list) keeps it open, with a plain header. */
function Fold(p: { k: string; title: string; count: number; open: boolean; needs: boolean; fixed: boolean; action?: Child; children?: Child }) {
  if (p.fixed) {
    return (
      <col gap={2} w="full">
        <SectionHeader title={`${p.title} · ${p.count}`}>{p.action}</SectionHeader>
        {p.children}
      </col>
    );
  }
  const state = p.open ? "expanded" : "collapsed";
  const label = `${p.title}, ${p.count}, ${state}${!p.open && p.needs ? ", needs you" : ""}`;
  return (
    <col gap={2} w="full">
      <SectionHeader title={p.open && p.k !== "boxes" ? p.title : `${p.title} · ${p.count}`}
        fold={{ k: `side-section-${p.k}`, label, open: p.open, needs: !p.open && p.needs, onPress: () => dispatch({ type: "toggleSidebar", key: p.k }) }}>
        {p.action}
      </SectionHeader>
      {p.open && p.children}
    </col>
  );
}

/** A manager and its workers; the chevron on its row folds the workers away. */
function ManagerGroup(p: { g: ManagerRow; fixed: boolean; animate: boolean; computer: boolean }) {
  const g = p.g;
  const k = `${g.item.key.host}/${g.item.key.box}`;
  const n = g.workers.length;
  const words = `${n} ${n === 1 ? "worker" : "workers"}`;
  const toggle = () => dispatch({ type: "toggleSidebar", key: `workers:${k}` });
  return (
    <col key={`side-manager-${g.item.key.host}-${g.item.key.box}`} gap={2} w="full">
      <row w="full" align="center">
        {n > 0 && !p.fixed
          ? (
            <row key={`side-workers-${k}`} w={16} h={28} center role="button"
              label={`${g.item.name}: ${words}, ${g.workersOpen ? "expanded" : "collapsed"}`} cursor="pointer" focusable onPress={toggle}>
              <icon size={10} color="text-tertiary">{g.workersOpen ? ("chevron-down" as const) : ("chevron-right" as const)}</icon>
            </row>
          )
          : <box w={16} />}
        <col grow={1} minW={0}><SidebarBox box={g.item} depth={0} animate={p.animate} computer={p.computer} /></col>
      </row>
      {g.workersOpen && g.workers.map((w: TreeBox) => <SidebarBox box={w.item} depth={Math.max(1, w.depth)} animate={p.animate} computer={p.computer} />)}
      {!g.workersOpen && n > 0 && (
        <row key={`side-workers-folded-${k}`} w="full" pl={40} pr={8} py={2} gap={6} align="center" role="button"
          label={`${words}, collapsed${g.workersNeeds ? ", needs you" : ""}`} cursor="pointer" focusable onPress={toggle}>
          <text {...T.caption}>{words}</text>
          {g.workersNeeds && <Dot color="accent" size={6} />}
        </row>
      )}
    </col>
  );
}

/** One archived box: when it will be purged, and Restore and Purge for it. */
function ArchivedBox(p: { r: ArchivedRow }) {
  const r = p.r;
  const k = `${r.item.key.host}-${r.item.key.box}`;
  const pick = () => dispatch({ type: "boxes", action: { kind: "pickArchived", key: r.item.key } });
  return (
    <row key={`side-archived-${k}`} w="full" px={8} py={6} gap={8} align="start" radius={7}
      fill={r.picked ? "surface" : "sidebar"} border={r.picked ? "border" : "sidebar"} borderWidth={1}
      opacity={r.item.reachable ? 1 : 0.6}>
      <semantics role="option" checked={r.picked}>
        <row key={`archived-pick-${k}`} w={16} h={16} center radius={4} fill={r.picked ? "accent" : "surface"}
        border={r.picked ? "accent" : "border"} borderWidth={1}
        label={`Select ${r.item.name} for purge`} cursor="pointer" focusable onPress={pick}>
        {r.picked && <text size={10} weight={700} color="on-accent">✓</text>}
      </row>
      </semantics>
      <col grow={1} minW={0} gap={2}>
        <text size={12.5} weight={500} color="text" noWrap truncate>{r.item.name}</text>
        <text {...T.caption} wrap>{r.note}</text>
        <row gap={12} pt={2}>
          {r.canRestore && (
            <Link k={`archived-restore-${k}`} onPress={() => dispatch({ type: "boxes", action: { kind: "confirm", key: r.item.key, action: "unarchive" } })}>Restore</Link>
          )}
          {r.canPurge && (
            <Link k={`archived-purge-${k}`} onPress={() => dispatch({ type: "boxes", action: { kind: "confirm", key: r.item.key, action: "purge" } })}>Purge</Link>
          )}
        </row>
      </col>
    </row>
  );
}

/** Collapsed by default at the bottom: archived boxes, which the server purges after a day. */
function Archived(p: { a: ArchivedSection; fixed: boolean }) {
  const a = p.a;
  if (a.rows.length === 0) return <col key="side-archived" />;
  const toggle = { k: "archived-toggle", label: `Archived, ${a.rows.length}`, open: a.open, onPress: () => dispatch({ type: "boxes", action: { kind: "toggleArchived" } }) };
  return (
    <col key="side-archived" gap={2} w="full">
      <SectionHeader title={`Archived · ${a.rows.length}`} {...(p.fixed ? {} : { fold: toggle })}>
        {a.open && a.picked > 0 && a.purgeLabel.length <= 9 && (
          <Link k="archived-purge-picked" onPress={() => dispatch({ type: "boxes", action: { kind: "purgePicked" } })}>{a.purgeLabel}</Link>
        )}
        {a.open && a.picked === 0 && a.rows.length > 1 && (
          <Link k="archived-pick-all" onPress={() => dispatch({ type: "boxes", action: { kind: "pickAllArchived" } })}>Select all</Link>
        )}
      </SectionHeader>
      {a.open && a.picked > 0 && a.purgeLabel.length > 9 && (
        <row px={8} pb={2}>
          <Link k="archived-purge-picked" onPress={() => dispatch({ type: "boxes", action: { kind: "purgePicked" } })}>{a.purgeLabel}</Link>
        </row>
      )}
      {a.open && a.rows.map((r) => <ArchivedBox r={r} />)}
    </col>
  );
}

/** Two or more boxes are picked: the count, Select All, and the actions every one of them allows.
 *  Each action opens its confirmation sheet, which names the boxes. */
function Bulk({ b }: { b: BulkBar }) {
  return (
    <SelectionBar k="box-selection-bar" bind={b.bind} title={`${b.count} selected`} hint={b.hint}
      aside={<Link k="select-all-boxes" onPress={() => dispatch({ type: "boxes", action: { kind: "selectAll" } })}>Select All</Link>}>
      <Button key="bulk-actions" variant="menu" title="Actions…" disabled={!b.ready} opacity={b.ready ? 1 : 0.5}
        onPress={() => dispatch({ type: "boxes", action: { kind: "bulkMenu" } })} />
    </SelectionBar>
  );
}

function NeedRow({ n }: { n: Need }) {
  return (
    <row key={`side-needs-${n.host}-${n.kind}-${n.id}`} w="full" px={8} py={6} gap={9} align="center" radius={8}
      fill="surface" border="activity-attention" borderWidth={1} role="button" label={`${n.short}, ${n.boxName}. Review`}
      cursor="pointer" focusable hover="hover"
      onPress={() => dispatch({ type: "shell", action: { what: "review", host: n.host, kind: n.kind, id: n.id } })}>
      <statusLight light="attention" />
      <col grow={1} minW={0} gap={1}>
        <text size={12.5} weight={600} color="text" noWrap truncate>{n.short}</text>
        <text {...T.caption} noWrap truncate>{n.boxName}</text>
      </col>
      <text size={11.5} weight={600} color="accent">Review</text>
    </row>
  );
}

/** The "+" beside Managers. */
function Add(p: { k: string; label: string; onPress: () => void }) {
  return (
    <row key={p.k} w={20} h={20} center radius={5} role="button" label={p.label} cursor="pointer" focusable
      hover="hover" onPress={p.onPress}>
      <icon size={12} color="text-secondary">{"plus" as const}</icon>
    </row>
  );
}

/** The usage card (Act 5 §1): a row per agent, closest to its limit first, at most three lines.
 * The whole card is one button that opens Harnesses › Usage. */
function UsageCardView({ c }: { c: UsageCard }) {
  return (
    <col key="side-usage-card" w="full" pad={10} gap={11} radius={10} fill="surface" shadow="card"
      role="button" label={`Usage. ${c.label}`} help={c.label} focusable cursor="pointer" hover="hover"
      onPress={() => dispatch({ type: "shell", action: { what: "harnessesTab", tab: "usage" } })}>
      {c.rows.map((r, i) => (
        <UsageAgentRow k={`usage-row-${i}`} agent={r.agent} name={r.name} percent={r.percent} window={r.window} used={r.used} close={r.close} {...(r.note !== undefined ? { note: r.note } : {})} />
      ))}
      {c.rest !== undefined && <UsageRestLine agents={c.rest.agents} text={c.rest.text} close={c.rest.close} />}
    </col>
  );
}

export function shellSidebar(_view: unknown, m: ShellSidebarModel) {
  const ready = m.harness === "ready";
  const badge = m.harness === "none" ? "Set up" : undefined;
  const anyManager = m.managers.length > 0;
  const narrowed = m.find.narrowed;
  // On Managers, or on Boxes while groups stand in for it: that section stays, even with no match
  // under it, so "+" is always there.
  const addManager = <Add k="side-manager-add" label="New manager" onPress={() => dispatch({ type: "shell", action: { what: "newManager" } })} />;
  return (
    <col key="shell-sidebar" w={m.width} h="full" fill="sidebar" px={10} pt={12} pb={10} gap={10}>
      <row key="side-brand" h={34} px={8} gap={8} align="center" radius={8} fill="surface" shadow="control"
        {...(m.menu ? { help: "Menu", cursor: "pointer", hover: "hover", onPress: () => dispatch({ type: "shell", action: { what: "menu" } }) } : {})}>
        <Dot color="accent" size={7} />
        <text size={12} weight={600} color="text" noWrap minW={58}>Discobox</text>
        <box grow={1} />
        {m.switch || m.pool
          ? (
            <row key="side-computer" h={22} px={6} gap={4} align="center" radius={6} fill="hover" role="button"
              label={`Computers: ${m.switch ? m.scope : (m.computer ?? "Computer")}${m.troubled ? ", one isn’t connected" : ""}`} help="Switch computer" cursor="pointer" focusable hover="selection"
              onPress={() => dispatch({ type: "shell", action: { what: "computerMenu" } })}>
              {m.troubled && <Dot color="accent" size={6} />}
              <text {...T.caption} color="text-secondary" noWrap truncate maxW={96}>{m.switch ? m.scope : (m.computer ?? "Computer")}</text>
              <icon size={10} color="text-tertiary">{"chevron-down" as const}</icon>
            </row>
          )
          : <>
            {m.computer !== undefined && m.computer.length <= 10 && <Label>{m.computer}</Label>}
            {m.computer !== undefined && m.computer.length > 10 && <text {...T.caption} noWrap truncate minW={0}>{m.computer}</text>}
          </>}
      </row>
      <col gap={2}>
        <Home selected={m.home} />
        <NavRow k="nav-work" icon="inbox" label="Work" selected={m.work} onPress={() => dispatch({ type: "shell", action: { what: "work" } })} />
      </col>
      <Find f={m.find} />
      <col grow={1} minH={0} gap={4} scrollY>
        <col gap={2} w="full">
          <row px={8} pt={10} pb={2} gap={6} align="center">
            <Label>Needs you</Label>
            <Badge count={m.needs.length} />
            <box grow={1} />
            <Link k="side-inbox-open" onPress={() => dispatch({ type: "approvals", action: { op: "inbox" } })}>All</Link>
          </row>
          {m.loaded && m.needs.length === 0 && !m.needsUnreadable && !m.needsUnread && <Empty variant="inline">Nothing needs you.</Empty>}
          {m.needs.length === 0 && m.needsUnreadable && <Empty variant="inline">Couldn’t read requests.</Empty>}
          {m.needs.map((n) => <NeedRow n={n} />)}
        </col>
        {m.current !== undefined && (
          <col key="side-current" gap={2} w="full">
            <SectionHeader title="Current box" />
            {/* One height for a manager's row and a box's: what is below stays put when it changes. */}
            <col w="full" minH={45}>
              <SidebarBox k="side-current-box" box={m.current} depth={0} animate={m.animate} computer={m.showComputer} />
            </col>
          </col>
        )}
        {!m.grouped && <Fold k="managers" fixed={narrowed} title="Managers" count={m.managers.length} open={m.managersOpen} needs={m.managersNeeds}
          action={addManager}>
          {m.loaded && !anyManager && !narrowed && (
            <Empty variant="inline">{ready
              ? "A manager follows a factory repo and runs its jobs. Ask your harness for one with +."
              : "A manager runs on a harness. Set one up first, then ask it for a manager with +."}</Empty>
          )}
          {m.managers.map((g) => <ManagerGroup g={g} fixed={narrowed} animate={m.animate} computer={m.showComputer} />)}
        </Fold>}
        {(!narrowed || m.grouped || m.boxCount > 0) && <Fold k="boxes" fixed={narrowed} title="Boxes" count={m.boxCount} open={m.boxesOpen} needs={m.boxesNeeds}
          action={m.grouped && addManager}>
          {m.loaded && m.boxCount === 0 && !narrowed && <Empty variant="inline">Boxes you start yourself show up here.</Empty>}
          {m.boxes.map((b: TreeBox) => <SidebarBox box={b.item} depth={b.depth} animate={m.animate} computer={m.showComputer} />)}
          {m.groups.map((g) => (
            <Group g={g} fixed={narrowed}>
              {g.items.map((b) => <SidebarBox box={b} depth={0} animate={m.animate} computer={m.showComputer} />)}
            </Group>
          ))}
        </Fold>}
        {m.find.empty && <NoMatch f={m.find} />}
        <Archived a={m.archived} fixed={narrowed} />
      </col>
      {m.bulk !== undefined && <Bulk b={m.bulk} />}
      <Hairline />
      <col key="side-setup" w="full" gap={2}>
        <NavRow k="nav-harnesses" icon="sparkles" label="Harnesses" {...(badge !== undefined ? { note: badge, hot: true } : {})}
          onPress={() => dispatch({ type: "shell", action: { what: "setup", target: "harnesses" } })} />
        <NavRow k="nav-credentials" icon="key" label="Credentials" onPress={() => dispatch({ type: "shell", action: { what: "setup", target: "credentials" } })} />
        <NavRow k="nav-settings" icon="gear" label="Settings" onPress={() => dispatch({ type: "shell", action: { what: "setup", target: "settings" } })} />
      </col>
      {m.usage !== undefined && <UsageCardView c={m.usage} />}
    </col>
  );
}
