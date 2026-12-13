// The new shell's sidebar (nav B, docs/design/new-shell/SPEC.md §1): Home on top; a tree of what
// needs you (approvals as rows you review), your managers with the workers under each, and every
// other box; then Setup as three icons at the bottom: Harnesses (with where harnesses stand),
// Credentials and Settings. Selection, the box menu and approvals go through Rust (`ShellSidebarModel`
// in src/ui/psycho/shell.rs).
import { dispatch } from "@app";
import type { UiEvent } from "@rune/ui";
import type { Child } from "@rune/ui";
import type { ArchivedRow, ArchivedSection, BoxItem, ManagerRow, Need, SetupTarget, ShellSidebarModel, TreeBox } from "../model";
import { Dot, Hairline, Label, Light, Link, T, boxAttention, boxRunning } from "./kit";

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
  return (
    <row key="nav-home" h={30} px={8} gap={10} align="center" radius={7} fill={p.selected ? "surface" : "sidebar"}
      border={p.selected ? "border" : "sidebar"} borderWidth={1} role="button" label="Home" cursor="pointer" focusable
      hover={p.selected ? "surface" : "hover"} onPress={() => dispatch({ type: "shellHome" })}>
      <row w={18} h={18} center radius={5} fill={p.selected ? "selection" : "hover"}>
        <text size={9.5} weight={700} color={p.selected ? "accent" : "text-secondary"}>H</text>
      </row>
      <text size={13} weight={p.selected ? 600 : 400} color="text" grow={1} noWrap>Home</text>
    </row>
  );
}

/** One row of the trees: a light, a title and a line under it. */
function Row(p: { box: BoxItem; depth: number; animate: boolean; computer: boolean }) {
  const b = p.box;
  const select = (e: UiEvent) => dispatch({ type: "selectBox", key: b.key, shift: e.shift === true, add: e.mod === true });
  return (
    <contextMenu menu="box" host={b.key.host} box={b.key.box}>
      <semantics role="option" checked={b.selected}>
        <row key={`side-box-${b.key.host}-${b.key.box}`} w="full" pl={8 + p.depth * 16} pr={8} py={6} gap={9} align="center"
          radius={7} opacity={b.reachable ? 1 : 0.6} fill={b.selected ? "surface" : "sidebar"}
          border={b.selected ? "border" : "sidebar"} borderWidth={1} label={`${b.title}, ${b.lifecycleTitle}`}
          cursor="pointer" focusable hover={b.selected ? "surface" : "hover"} onPress={select}>
          <row w={12} center><Light state={lightOf(b)} animate={p.animate} /></row>
          <col gap={1} grow={1} minW={0}>
            <text size={12.5} weight={b.selected ? 600 : 500} color="text" noWrap truncate>{b.title}</text>
            <text {...T.caption} noWrap truncate>{sub(b, p.computer)}</text>
          </col>
        </row>
      </semantics>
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
      <row px={8} pt={10} pb={2} gap={6} align="center">
        <row key={`side-section-${p.k}`} gap={6} align="center" grow={1} role="button" label={label}
          cursor="pointer" focusable onPress={() => dispatch({ type: "toggleSidebar", key: p.k })}>
          <icon size={10} color="text-tertiary">{p.open ? ("chevron-down" as const) : ("chevron-right" as const)}</icon>
          <Label>{p.open && p.k !== "boxes" ? p.title : `${p.title} · ${p.count}`}</Label>
          {!p.open && p.needs && <Dot color="accent" size={6} />}
        </row>
        {p.action}
      </row>
      {p.open && p.children}
    </col>
  );
}

/** A manager and its workers; the chevron on its row folds the workers away. */
function ManagerGroup(p: { g: ManagerRow; animate: boolean; computer: boolean }) {
  const g = p.g;
  const k = `${g.item.key.host}/${g.item.key.box}`;
  const n = g.workers.length;
  const words = `${n} ${n === 1 ? "worker" : "workers"}`;
  const toggle = () => dispatch({ type: "toggleSidebar", key: `workers:${k}` });
  return (
    <col key={`side-manager-${g.item.key.host}-${g.item.key.box}`} gap={2} w="full">
      <row w="full" align="center">
        {n > 0
          ? (
            <row key={`side-workers-${k}`} w={16} h={28} center role="button"
              label={`${g.item.title}: ${words}, ${g.workersOpen ? "expanded" : "collapsed"}`} cursor="pointer" focusable onPress={toggle}>
              <icon size={10} color="text-tertiary">{g.workersOpen ? ("chevron-down" as const) : ("chevron-right" as const)}</icon>
            </row>
          )
          : <box w={16} />}
        <col grow={1} minW={0}><Row box={g.item} depth={0} animate={p.animate} computer={p.computer} /></col>
      </row>
      {g.workersOpen && g.workers.map((w: TreeBox) => <Row box={w.item} depth={Math.max(1, w.depth)} animate={p.animate} computer={p.computer} />)}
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

function Section(p: { title: string; action?: Child; children?: Child }) {
  return (
    <col gap={2} w="full">
      <row px={8} pt={10} pb={2} gap={6} align="center"><Label>{p.title}</Label><box grow={1} />{p.action}</row>
      {p.children}
    </col>
  );
}

/** One archived box: when it will be purged, and Restore and Purge for it. */
function ArchivedBox(p: { r: ArchivedRow }) {
  const r = p.r;
  const k = `${r.item.key.host}-${r.item.key.box}`;
  const pick = () => dispatch({ type: "pickArchived", key: r.item.key });
  return (
    <row key={`side-archived-${k}`} w="full" px={8} py={6} gap={8} align="start" radius={7}
      fill={r.picked ? "surface" : "sidebar"} border={r.picked ? "border" : "sidebar"} borderWidth={1}
      opacity={r.item.reachable ? 1 : 0.6}>
      <semantics role="option" checked={r.picked}>
        <row key={`archived-pick-${k}`} w={16} h={16} center radius={4} fill={r.picked ? "accent" : "surface"}
        border={r.picked ? "accent" : "border"} borderWidth={1}
        label={`Select ${r.item.title} for purge`} cursor="pointer" focusable onPress={pick}>
        {r.picked && <text size={10} weight={700} color="on-accent">✓</text>}
      </row>
      </semantics>
      <col grow={1} minW={0} gap={2}>
        <text size={12.5} weight={500} color="text" noWrap truncate>{r.item.title}</text>
        <text {...T.caption} wrap>{r.note}</text>
        <row gap={12} pt={2}>
          {r.canRestore && (
            <Link k={`archived-restore-${k}`} onPress={() => dispatch({ type: "confirmBox", key: r.item.key, action: "unarchive" })}>Restore</Link>
          )}
          {r.canPurge && (
            <Link k={`archived-purge-${k}`} onPress={() => dispatch({ type: "confirmBox", key: r.item.key, action: "purge" })}>Purge</Link>
          )}
        </row>
      </col>
    </row>
  );
}

/** Collapsed by default at the bottom: archived boxes, which the server purges after a day. */
function Archived(p: { a: ArchivedSection }) {
  const a = p.a;
  if (a.rows.length === 0) return <col key="side-archived" />;
  return (
    <col key="side-archived" gap={2} w="full">
      <row px={8} pt={10} pb={2} gap={6} align="center">
        <row key="archived-toggle" gap={6} align="center" grow={1} role="button"
          label={`Archived, ${a.rows.length}`} cursor="pointer" focusable onPress={() => dispatch({ type: "toggleArchived" })}>
          <icon size={10} color="text-tertiary">{a.open ? ("chevron-down" as const) : ("chevron-right" as const)}</icon>
          <Label>{`Archived · ${a.rows.length}`}</Label>
        </row>
        {a.open && a.picked > 0 && a.purgeLabel.length <= 9 && (
          <Link k="archived-purge-picked" onPress={() => dispatch({ type: "purgePicked" })}>{a.purgeLabel}</Link>
        )}
        {a.open && a.picked === 0 && a.rows.length > 1 && (
          <Link k="archived-pick-all" onPress={() => dispatch({ type: "pickAllArchived" })}>Select all</Link>
        )}
      </row>
      {a.open && a.picked > 0 && a.purgeLabel.length > 9 && (
        <row px={8} pb={2}>
          <Link k="archived-purge-picked" onPress={() => dispatch({ type: "purgePicked" })}>{a.purgeLabel}</Link>
        </row>
      )}
      {a.open && a.rows.map((r) => <ArchivedBox r={r} />)}
    </col>
  );
}

function Empty(p: { children: string }) {
  return <row px={8} py={4} w="full"><text {...T.caption} color="text-tertiary" grow={1} wrap>{p.children}</text></row>;
}

function NeedRow({ n }: { n: Need }) {
  return (
    <row key={`side-needs-${n.host}-${n.kind}-${n.id}`} w="full" px={8} py={6} gap={9} align="center" radius={7}
      fill="selection" border="accent" borderWidth={1} role="button" label={`${n.short}, ${n.boxName}. Review`}
      cursor="pointer" focusable hover="selection"
      onPress={() => dispatch({ type: "shellReview", host: n.host, kind: n.kind, id: n.id })}>
      <Dot color="accent" size={7} />
      <col grow={1} minW={0} gap={1}>
        <text size={12.5} weight={600} color="text" noWrap truncate>{n.short}</text>
        <text {...T.caption} noWrap truncate>{n.boxName}</text>
      </col>
      <text size={11} weight={600} color="accent">Review</text>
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

const SETUP: { k: string; target: SetupTarget; glyph: string; title: string }[] = [
  { k: "nav-harnesses", target: "harnesses", glyph: "Hs", title: "Harnesses" },
  { k: "nav-credentials", target: "credentials", glyph: "K", title: "Credentials" },
  { k: "nav-settings", target: "settings", glyph: "S", title: "Settings" },
];

/** One of Setup's three icons. Harnesses carries where harnesses stand: an accent dot and its
 * badge when they need you, an ink dot when they're ready. */
function SetupIcon(p: { n: (typeof SETUP)[number]; badge?: string; ok: boolean }) {
  const n = p.n;
  const warn = p.badge !== undefined;
  return (
    <col key={n.k} grow={1} w={1} gap={3} align="center" py={6} radius={7} fill="sidebar" border="sidebar" borderWidth={1}
      role="button" label={warn ? `${n.title}: ${p.badge}` : n.title} cursor="pointer" focusable hover="hover"
      onPress={() => dispatch({ type: "shellSetup", target: n.target })}>
      <row w={26} h={26} center radius={7} fill="surface" border={warn ? "accent" : "border"} borderWidth={1}>
        <text size={10} weight={700} color={warn ? "accent" : "text-secondary"}>{n.glyph}</text>
        {(warn || p.ok) && <box pin={{ top: -3, right: -3 }} w={9} h={9} radius={5} fill={warn ? "accent" : "text"} border="sidebar" borderWidth={1.5} />}
      </row>
      <text {...T.caption} color={warn ? "accent" : "text-secondary"} weight={warn ? 600 : 400} noWrap>{warn ? p.badge! : n.title}</text>
    </col>
  );
}

export function shellSidebar(_view: unknown, m: ShellSidebarModel) {
  const badge = m.harness === "none" ? "Set up" : undefined;
  const ready = m.harness === "ready";
  const anyManager = m.managers.length > 0;
  return (
    <col key="shell-sidebar" w={232} h="full" fill="sidebar" px={10} pt={12} pb={10} gap={10}>
      <row key="side-brand" h={34} px={8} gap={8} align="center" radius={8} fill="surface" border="border" borderWidth={1}
        {...(m.menu ? { help: "Menu", cursor: "pointer", hover: "hover", onPress: () => dispatch({ type: "shellMenu" }) } : {})}>
        <Dot color="accent" size={7} />
        <text size={12} weight={600} color="text" noWrap minW={58}>Discobox</text>
        <box grow={1} />
        {m.switch || m.pool
          ? (
            <row key="side-computer" h={22} px={6} gap={4} align="center" radius={6} fill="hover" role="button"
              label={`Computers: ${m.switch ? m.scope : (m.computer ?? "Computer")}${m.troubled ? ", one isn’t connected" : ""}`} help="Switch computer" cursor="pointer" focusable hover="selection"
              onPress={() => dispatch({ type: "computerMenu" })}>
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
      <col gap={2}><Home selected={m.home} /></col>
      <col grow={1} minH={0} gap={4} scrollY>
        <Section title={m.needs.length > 0 ? `Needs you · ${m.needs.length}` : "Needs you"}
          action={<Link k="side-inbox-open" onPress={() => dispatch({ type: "shellInbox" })}>All</Link>}>
          {m.loaded && m.needs.length === 0 && !m.needsUnreadable && !m.needsUnread && <Empty>Nothing needs you.</Empty>}
          {m.needs.length === 0 && m.needsUnreadable && <Empty>Couldn’t read requests.</Empty>}
          {m.needs.map((n) => <NeedRow n={n} />)}
        </Section>
        <Fold k="managers" title="Managers" count={m.managers.length} open={m.managersOpen} needs={m.managersNeeds}
          action={<Add k="side-manager-add" label="New manager" onPress={() => dispatch({ type: "shellNewManager" })} />}>
          {m.loaded && !anyManager && (
            <Empty>{ready
              ? "A manager follows a factory repo and runs its jobs. Ask your harness for one with +."
              : "A manager runs on a harness. Set one up first, then ask it for a manager with +."}</Empty>
          )}
          {m.managers.map((g) => <ManagerGroup g={g} animate={m.animate} computer={m.showComputer} />)}
        </Fold>
        <Fold k="boxes" title="Boxes" count={m.boxes.length} open={m.boxesOpen} needs={m.boxesNeeds}>
          {m.loaded && m.boxes.length === 0 && <Empty>Boxes you start yourself show up here.</Empty>}
          {m.boxes.map((b: TreeBox) => <Row box={b.item} depth={b.depth} animate={m.animate} computer={m.showComputer} />)}
        </Fold>
        <Archived a={m.archived} />
      </col>
      <Hairline />
      <row key="side-setup" w="full" gap={2}>
        {SETUP.map((n) => <SetupIcon n={n} ok={n.target === "harnesses" && ready} {...(n.target === "harnesses" && badge !== undefined ? { badge } : {})} />)}
      </row>
    </col>
  );
}
