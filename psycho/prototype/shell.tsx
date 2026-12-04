// The prototype's sidebar: the computer, Home / Inbox / Credentials, then what needs you, your
// managers with the boxes they run nested under them, and every other box as a tree.
import type { Child } from "@rune/ui";
import type { BoxModel, PrototypeModel, Screen } from "../model";
import { Btn, C, Dot, Label, Light, T, go } from "./kit";
import { ago, approvalShort, taskSub } from "./copy";

type Nav = { k: string; glyph: string; title: string; screen: Screen; count?: number };

function NavRow(p: { n: Nav; selected: boolean }) {
  const n = p.n;
  return (
    <row key={n.k} h={30} px={8} gap={10} align="center" radius={7} fill={p.selected ? C.window : C.sidebar}
      border={p.selected ? C.line : C.sidebar} borderWidth={1} role="button" label={n.title} cursor="pointer" focusable
      hover={p.selected ? C.window : C.hover} onPress={go({ op: "nav", screen: n.screen })}>
      <row w={18} h={18} center radius={5} fill={p.selected ? C.accentSoft : C.block}>
        <text size={9.5} weight={700} color={p.selected ? C.accent : C.ink2}>{n.glyph}</text>
      </row>
      <text size={13} weight={p.selected ? 600 : 400} color={C.ink} grow={1} noWrap>{n.title}</text>
      {n.count !== undefined && n.count > 0 && <text size={11} weight={600} color={C.accent}>{String(n.count)}</text>}
    </row>
  );
}

/** One row of the trees: a light, a title and a line under it. */
function Row(p: { k: string; title: string; sub: string; light: string; depth?: number; selected?: boolean; trailing?: Child; onPress: () => void }) {
  const selected = p.selected === true;
  return (
    <row key={p.k} pl={8 + (p.depth ?? 0) * 16} pr={8} py={6} gap={9} align="center" radius={7}
      fill={selected ? C.window : C.sidebar} border={selected ? C.line : C.sidebar} borderWidth={1}
      role="button" label={p.title} cursor="pointer" focusable hover={selected ? C.window : C.hover} onPress={p.onPress}>
      {(p.depth ?? 0) > 0 && <text size={11} color={C.ink3}>└</text>}
      <row w={12} center><Light state={p.light} /></row>
      <col gap={1} grow={1} minW={0}>
        <text size={12.5} weight={selected ? 600 : 500} color={C.ink} noWrap truncate>{p.title}</text>
        <text {...T.caption} noWrap truncate>{p.sub}</text>
      </col>
      {p.trailing}
    </row>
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

function boxLight(b: BoxModel): string {
  return b.attention ? "attention" : b.running ? "done" : "idle";
}

function boxSub(b: BoxModel): string {
  if (b.attention) return b.status;
  const where = [b.repo, b.branch].filter((x) => x !== undefined).join(" · ");
  return where !== "" ? `${b.status} · ${where}` : b.status;
}

export function Sidebar({ m }: { m: PrototypeModel }) {
  const g = m.manager;
  const open = m.screen === "boxes" ? m.openBox?.id : undefined;
  // In the demo the manager and its workers stand for demo boxes; those appear under it.
  const claimed = new Set(g !== undefined ? [m.managerBox, ...g.tasks.map((t) => t.demoBox)] : []);
  const others = m.boxes.filter((b) => !claimed.has(b.id));
  const shown = new Set(others.map((b) => b.id));
  const nav: Nav[] = [
    { k: "nav-home", glyph: "H", title: "Home", screen: "home" },
    { k: "nav-inbox", glyph: "I", title: "Inbox", screen: "inbox", count: m.approvals.length },
    { k: "nav-credentials", glyph: "K", title: "Credentials", screen: "credentials" },
  ];
  const navScreen = m.screen === "explainer" ? "credentials" : m.screen;
  return (
    <col key="proto-sidebar" w={232} h="full" fill={C.sidebar} px={10} pt={12} pb={10} gap={10}>
      <row h={34} px={8} gap={8} align="center" radius={8} fill={C.window} border={C.line} borderWidth={1}>
        <Dot color={C.accent} size={7} />
        <text size={12} weight={600} color={C.ink} grow={1} noWrap truncate>{m.computer}</text>
        <Label>Demo</Label>
      </row>
      <col gap={2}>{nav.map((n) => <NavRow n={n} selected={n.screen === navScreen} />)}</col>
      <col grow={1} minH={0} gap={4} scrollY>
        {m.approvals.length > 0 && (
          <Section title={`Needs you · ${m.approvals.length}`}>
            {m.approvals.map((a, i) => (
              <Row k={`side-needs-${i}`} title={approvalShort(a)} sub={`${a.boxName} · ${ago(a.age)}`} light="attention"
                trailing={<text size={11} weight={600} color={C.accent}>Review</text>} onPress={go({ op: "review", id: a.id })} />
            ))}
          </Section>
        )}
        <Section title="Managers"
          action={g === undefined ? undefined : <text size={11} color={C.ink3}>{String(1)}</text>}>
          {g === undefined
            ? <Row k="side-manager-new" title="Set up a manager" sub="It watches a repo and runs jobs" light="idle" onPress={go({ op: "nav", screen: "home" })} />
            : <col gap={2} w="full">
              <Row k="side-manager-0" title={g.name} sub={g.repo ?? "No repository yet"}
                light={g.repo === undefined ? "idle" : g.assessment !== undefined ? "working" : "done"}
                selected={m.screen === "manager" || (open === m.managerBox && m.openedTask === undefined)}
                onPress={go({ op: "nav", screen: "manager" })} />
              {g.tasks.map((t, i) => (
                <Row k={`side-worker-${i}`} depth={1} title={t.title} sub={taskSub(t)}
                  light={t.state === "waiting" ? "attention" : t.state === "working" ? "working" : t.state === "done" ? "done" : "idle"}
                  selected={open !== undefined && m.openedTask === i} onPress={go({ op: "openTask", index: i })} />
              ))}
            </col>}
        </Section>
        <Section title={`Boxes · ${others.length}`}>
          {others.length === 0 && <row px={8} py={4}><text {...T.caption} color={C.ink3}>Boxes you start yourself show up here.</text></row>}
          {others.map((b) => (
            <Row k={`side-box-${b.id}`} depth={b.parent !== undefined && shown.has(b.parent) ? 1 : 0} title={b.title}
              sub={boxSub(b)} light={boxLight(b)} selected={open === b.id && m.openedTask === undefined}
              onPress={go({ op: "selectBox", id: b.id })} />
          ))}
        </Section>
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
