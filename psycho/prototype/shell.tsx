// The prototype's sidebar: computer, primary nav, then Needs you / Managers / Working.
import type { Child } from "@rune/ui";
import type { PrototypeModel, Screen } from "../model";
import { Btn, C, Dot, Label, Light, T, Tile, go } from "./kit";
import { ago, approvalShort, initials, taskSub } from "./copy";

/** One row of the sidebar's lists. */
type SideItem = { title: string; sub: string; light: string; review?: string; selected?: boolean; task?: number };

type Nav = { k: string; glyph: string; title: string; screen?: Screen; count?: number; attention?: boolean; classic?: boolean };

function NavRow(p: { n: Nav; selected: boolean; dim: boolean }) {
  const n = p.n;
  const press = n.classic === true ? go({ op: "classic" }) : n.screen !== undefined ? go({ op: "nav", screen: n.screen }) : undefined;
  return (
    <row key={n.k} h={30} px={8} gap={10} align="center" radius={7} fill={p.selected ? C.window : C.sidebar}
      border={p.selected ? C.line : C.sidebar} borderWidth={1} role="button" label={n.title} cursor="pointer" focusable
      hover={p.selected ? C.window : C.hover} {...(press !== undefined ? { onPress: press } : {})}>
      <row w={18} h={18} center radius={5} fill={p.selected ? C.accentSoft : C.block}>
        <text size={9.5} weight={700} color={p.selected ? C.accent : C.ink2}>{n.glyph}</text>
      </row>
      <text size={13} weight={p.selected ? 600 : 400} color={p.dim ? C.ink3 : C.ink} grow={1} noWrap>{n.title}</text>
      {n.count !== undefined && n.count > 0 && (
        <text size={11} weight={600} color={n.attention === true ? C.accent : C.ink3}>{String(n.count)}</text>
      )}
    </row>
  );
}

function Item(p: { item: SideItem; k: string; onPress?: () => void }) {
  const it = p.item;
  const selected = it.selected === true;
  return (
    <row key={p.k} px={8} py={7} gap={9} align="center" radius={7} fill={selected ? C.window : C.sidebar}
      border={selected ? C.line : C.sidebar} borderWidth={1}
      {...(p.onPress !== undefined ? { onPress: p.onPress, cursor: "pointer" as const, hover: C.hover, role: "button" as const, label: it.title } : {})}>
      <row w={12} center><Light state={it.light} /></row>
      <col gap={1} grow={1} minW={0}>
        <text size={12.5} weight={500} color={C.ink} noWrap truncate>{it.title}</text>
        <text {...T.caption} noWrap truncate>{it.sub}</text>
      </col>
      {it.review !== undefined && <text size={11} weight={600} color={C.accent}>Review</text>}
    </row>
  );
}

function Section(p: { title: string; children?: Child }) {
  return (
    <col gap={2} w="full">
      <row px={8} pt={8} pb={2}><Label>{p.title}</Label></row>
      {p.children}
    </col>
  );
}

export function Sidebar({ m }: { m: PrototypeModel }) {
  const g = m.manager;
  const hasManager = g !== undefined;
  const needsYou: SideItem[] = m.approvals.map((a) => ({
    title: approvalShort(a), sub: `${a.boxName} · ${ago(a.age)}`, light: "attention", review: a.id,
  }));
  const managers: SideItem[] = g === undefined ? [] : [{
    title: g.name, sub: g.repo ?? "No repository yet", light: g.repo === undefined ? "idle" : "working", selected: m.screen === "manager",
  }];
  const working: SideItem[] = (g?.tasks ?? [])
    .map((t, i) => ({ t, i }))
    .filter(({ t }) => t.state === "working" || t.state === "waiting")
    .map(({ t, i }) => ({ title: t.title, sub: taskSub(t), light: t.state === "waiting" ? "attention" : "working", task: i }));
  const screen = m.screen === "setup" ? (hasManager ? "manager" : "home") : m.screen === "explainer" ? "credentials" : m.screen;
  const nav: Nav[] = [
    { k: "nav-home", glyph: "H", title: "Home", screen: "home" },
    { k: "nav-managers", glyph: "M", title: "Managers", screen: hasManager ? "manager" : "home", count: managers.length },
    { k: "nav-inbox", glyph: "I", title: "Inbox", screen: "inbox", count: m.approvals.length, attention: true },
    { k: "nav-boxes", glyph: "B", title: "Boxes", screen: "boxes" },
    { k: "nav-credentials", glyph: "K", title: "Credentials", screen: "credentials" },
  ];
  const selected = (n: Nav) =>
    n.k === "nav-managers" ? screen === "manager" : n.k === "nav-home" ? screen === "home" : n.screen === screen;
  return (
    <col key="proto-sidebar" w={232} h="full" fill={C.sidebar} px={10} pt={12} pb={10} gap={12}>
      <row h={34} px={8} gap={8} align="center" radius={8} fill={C.window} border={C.line} borderWidth={1}>
        <Dot color={C.accent} size={7} />
        <text size={12} weight={600} color={C.ink} grow={1} noWrap truncate>{m.computer}</text>
        <Label>Demo</Label>
      </row>
      <col gap={2}>
        {nav.map((n) => <NavRow n={n} selected={selected(n)} dim={!hasManager && n.k !== "nav-home" && n.k !== "nav-credentials" && n.k !== "nav-boxes"} />)}
      </col>
      <col grow={1} minH={0} gap={4} scrollY>
        {needsYou.length > 0 && (
          <Section title={`Needs you · ${needsYou.length}`}>
            {needsYou.map((it, i) => (
              <Item k={`side-needs-${i}`} item={it} onPress={go({ op: "review", id: it.review ?? "" })} />
            ))}
          </Section>
        )}
        {managers.length > 0 && (
          <Section title="Managers">
            {managers.map((it, i) => <Item k={`side-manager-${i}`} item={it} onPress={go({ op: "nav", screen: "manager" })} />)}
          </Section>
        )}
        {working.length > 0 && (
          <Section title={`Working · ${working.length}`}>
            {working.map((it, i) => <Item k={`side-working-${i}`} item={it} onPress={go({ op: "openTask", index: it.task ?? 0 })} />)}
          </Section>
        )}
      </col>
      <col gap={6} pad={10} radius={10} fill={C.window} border={C.line} borderWidth={1}>
        <text {...T.caption}>Prototype · demo data only</text>
        <row gap={6}>
          <Btn k="proto-classic" small onPress={go({ op: "classic" })}>Classic view</Btn>
          <Btn k="proto-restart" small kind="ghost" onPress={go({ op: "restart" })}>Start over</Btn>
        </row>
      </col>
    </col>
  );
}

/** The rail's width; `RAIL_WIDTH` in src/ui/psycho/prototype.rs adds its hairline. */
export const RAIL = 56;

function RailButton(p: { k: string; glyph: string; title: string; selected: boolean; badge?: number; onPress: () => void }) {
  return (
    <col key={p.k} w={40} h={40} center radius={9} fill={p.selected ? C.window : C.sidebar}
      border={p.selected ? C.line : C.sidebar} borderWidth={1} role="button" label={p.title} cursor="pointer" focusable
      hover={p.selected ? C.window : C.hover} onPress={p.onPress}>
      <row w={22} h={22} center radius={6} fill={p.selected ? C.accentSoft : C.block}>
        <text size={10.5} weight={700} color={p.selected ? C.accent : C.ink2}>{p.glyph}</text>
      </row>
      {p.badge !== undefined && p.badge > 0 && <text size={9} weight={700} color={C.accent}>{String(p.badge)}</text>}
    </col>
  );
}

/** The sidebar folded to icons, on Boxes, so the classic box list and terminal get the room. */
export function Rail({ m }: { m: PrototypeModel }) {
  const g = m.manager;
  const waiting = m.approvals.length;
  return (
    <col key="proto-rail" w={RAIL} h="full" fill={C.sidebar} pt={12} pb={10} gap={6} align="center">
      <RailButton k="rail-home" glyph="H" title="Home" selected={false} onPress={go({ op: "nav", screen: "home" })} />
      <RailButton k="rail-managers" glyph="M" title="Managers" selected={false}
        onPress={go({ op: "nav", screen: g !== undefined ? "manager" : "home" })} />
      <RailButton k="rail-inbox" glyph="I" title="Inbox" selected={false} badge={waiting} onPress={go({ op: "nav", screen: "inbox" })} />
      <RailButton k="rail-boxes" glyph="B" title="Boxes" selected onPress={go({ op: "nav", screen: "boxes" })} />
      <RailButton k="rail-credentials" glyph="K" title="Credentials" selected={false} onPress={go({ op: "nav", screen: "credentials" })} />
      <box grow={1} />
      {g !== undefined && (
        <col key="rail-manager" w={40} h={40} center radius={9} role="button" label={g.name} cursor="pointer" focusable
          hover={C.hover} onPress={go({ op: "nav", screen: "manager" })}>
          <Tile dark size={28}>{initials(g.name)}</Tile>
        </col>
      )}
      {waiting > 0 && <Dot color={C.accent} />}
    </col>
  );
}
