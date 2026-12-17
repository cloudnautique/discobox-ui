// The new shell's sidebar (nav B, docs/design/new-shell/SPEC.md §1): Home, Needs you (with what waits,
// counted; Act 6 board 26) and Work on top; your managers; then Tasks (every task, on its own page
// since Act 6), Harnesses (with where harnesses stand), Credentials and Settings at the bottom.
// Selection, the box menu and approvals go through Rust (`ShellSidebarModel` in src/ui/psycho/shell.rs).
import { send } from "../send";
import type { UiEvent } from "@rune/ui";
import type { Child } from "@rune/ui";
import type { BoxItem, BulkBar, ManagerRow, SaidLine, ShellSidebarModel, UsageCard } from "../model";
import { Label, T } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { SelectionBar } from "../kit/cards";
import { Dot, Light, boxAttention, boxLight, boxRunning } from "../kit/indicators";
import { Empty } from "../kit/empty";
import { Hairline, NavRow, SectionHeader, SelectableRow } from "../kit/rows";
import { Avatar } from "../kit/avatar";
import { UsageAgentRow, UsageRestLine } from "../kit/usage";

/** The line under a row's title: what needs doing, else where it is. */
function sub(b: BoxItem, computer: boolean): string {
  if (b.pending !== undefined) return "Working on it…";
  const first = b.thisBox ? `This task · ${b.lifecycleTitle}` : b.lifecycleTitle;
  if (boxAttention(b)) return computer ? `${first} · ${b.computer}` : first;
  const where = [b.repository, b.branch, computer ? b.computer : undefined].filter((x) => x !== undefined).join(" · ");
  return where !== "" ? `${first} · ${where}` : first;
}

function Home(p: { selected: boolean }) {
  return <NavRow k="nav-home" icon="home" label="Home" selected={p.selected} onPress={() => send.shell({ op: "home" })} />;
}

/** A manager's row: its avatar, its name and a status line. (A box that isn't a manager, which
 * a pool's computer may still list, has its 7 px light instead.) */
function SidebarBox(p: { box: BoxItem; depth: number; animate: boolean; computer: boolean; k?: string; said?: SaidLine }) {
  const b = p.box;
  const manager = b.avatar.kind === "manager";
  // A manager's line (Act 6): what it last said to you, else *Stopped*, else where it is.
  const line = manager && p.said !== undefined ? p.said.text : manager && !boxRunning(b) && b.pending === undefined ? "Stopped" : sub(b, p.computer);
  const select = (e: UiEvent) => send.boxes({ op: "select", key: b.key, shift: e.shift === true, add: e.mod === true });
  return (
    <contextMenu menu="box" host={b.key.host} box={b.key.box}>
      <SelectableRow variant="sidebar" key={p.k ?? `side-box-${b.key.host}-${b.key.box}`} selected={b.selected}
        depth={p.depth} manager={manager} reachable={b.reachable} label={`${b.name}, ${b.lifecycleTitle}`} onPress={select}>
        {manager ? <Avatar avatar={b.avatar} size={26} /> : <row w={12} center><Light state={boxLight(b)} animate={p.animate} /></row>}
        <col gap={1} grow={1} minW={0}>
          <row w="full" gap={6} align="center">
            <text size={manager ? 13 : 12.5} weight={500} color="text" noWrap truncate grow={1} minW={0}>{b.name}</text>
            {manager && p.said !== undefined && <text {...T.caption} color="text-tertiary" noWrap>{p.said.when}</text>}
          </row>
          <text {...T.caption} noWrap truncate>{line}</text>
        </col>
        {manager && boxLight(b) !== "idle" && <Light state={boxLight(b)} animate={p.animate} />}
      </SelectableRow>
    </contextMenu>
  );
}

/** A section whose header collapses it: a chevron, the title, and, collapsed, the count and a dot
 *  when something inside needs you. The header is a button, so the keyboard reaches it. */
function Fold(p: { k: string; title: string; count: number; open: boolean; needs: boolean; action?: Child; children?: Child }) {
  const state = p.open ? "expanded" : "collapsed";
  const label = `${p.title}, ${p.count}, ${state}${!p.open && p.needs ? ", needs you" : ""}`;
  return (
    <col gap={2} w="full">
      <SectionHeader title={p.open ? p.title : `${p.title} · ${p.count}`}
        fold={{ k: `side-section-${p.k}`, label, open: p.open, needs: !p.open && p.needs, onPress: () => send.shell({ op: "foldSection", key: p.k }) }}>
        {p.action}
      </SectionHeader>
      {p.open && p.children}
    </col>
  );
}

/** Two or more boxes are picked: the count, Select All, and the actions every one of them allows.
 *  Each action opens its confirmation sheet, which names the boxes. */
function Bulk({ b }: { b: BulkBar }) {
  return (
    <SelectionBar k="box-selection-bar" bind={b.bind} title={`${b.count} selected`} hint={b.hint}
      aside={<Link k="select-all-boxes" onPress={() => send.boxes({ op: "selectAll" })}>Select All</Link>}>
      <Button key="bulk-actions" title="Actions…" disabled={!b.ready} opacity={b.ready ? 1 : 0.5}
        onPress={() => send.boxes({ op: "bulkMenu" })} />
    </SelectionBar>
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
      onPress={() => send.harnesses({ op: "tab", tab: "usage" })}>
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
  const addManager = <Add k="side-manager-add" label="New manager" onPress={() => send.shell({ op: "newManager" })} />;
  return (
    <col key="shell-sidebar" w={m.width} h="full" fill="sidebar" px={10} pt={12} pb={10} gap={10}>
      <row key="side-brand" h={34} px={8} gap={8} align="center" radius={8} fill="surface" shadow="control"
        {...(m.menu ? { help: "Menu", cursor: "pointer", hover: "hover", onPress: () => send.shell({ op: "menu" }) } : {})}>
        <Dot color="accent" size={7} />
        <text size={12} weight={600} color="text" noWrap minW={58}>Discobox</text>
        <box grow={1} />
        {m.switch || m.pool
          ? (
            <row key="side-computer" h={22} px={6} gap={4} align="center" radius={6} fill="hover" role="button"
              label={`Computers: ${m.switch ? m.scope : (m.computer ?? "Computer")}${m.troubled ? ", one isn’t connected" : ""}`} help="Switch computer" cursor="pointer" focusable hover="selection"
              onPress={() => send.shell({ op: "computerMenu" })}>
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
        <NavRow k="nav-needs-you" icon="inbox" label="Needs you" selected={m.needsYou} badge={m.needsCount}
          onPress={() => send.asks({ op: "open" })} />
        <NavRow k="nav-work" icon="inbox" label="Work" selected={m.work} onPress={() => send.shell({ op: "work" })} />
      </col>
      <col grow={1} minH={0} gap={4} scrollY>
        <Fold k="managers" title="Managers" count={m.managers.length} open={m.managersOpen} needs={m.managersNeeds}
          action={addManager}>
          {m.loaded && !anyManager && (
            <Empty variant="inline">{ready
              ? "A manager follows a factory repo and runs tasks for it. Ask your harness for one with +."
              : "A manager runs on a harness. Set one up first, then ask it for a manager with +."}</Empty>
          )}
          {m.managers.map((g: ManagerRow) => (
            <SidebarBox box={g.item} depth={0} animate={m.animate} computer={m.showComputer} {...(g.said !== undefined ? { said: g.said } : {})} />
          ))}
        </Fold>
      </col>
      {m.bulk !== undefined && <Bulk b={m.bulk} />}
      <Hairline />
      <col key="side-setup" w="full" gap={2}>
        <NavRow k="nav-tasks" icon="tasks" label="Tasks" note={String(m.taskCount)} selected={m.taskboard}
          onPress={() => send.shell({ op: "taskboard" })} />
        <NavRow k="nav-harnesses" icon="sparkles" label="Harnesses" {...(badge !== undefined ? { note: badge, hot: true } : {})}
          onPress={() => send.shell({ op: "setup", target: "harnesses" })} />
        <NavRow k="nav-credentials" icon="key" label="Credentials" onPress={() => send.shell({ op: "setup", target: "credentials" })} />
        <NavRow k="nav-settings" icon="gear" label="Settings" onPress={() => send.shell({ op: "setup", target: "settings" })} />
      </col>
      {m.usage !== undefined && <UsageCardView c={m.usage} />}
    </col>
  );
}
