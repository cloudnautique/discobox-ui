// Wireframe kit for the onboarding design (docs/design/onboarding/README.md). Throwaway: these
// are review sketches, rendered by `cargo test design_onboarding -- --ignored`
// (src/ui/psycho/design.rs). Greyscale plus one accent. The type scale, spacing and radii are
// the proposal in the README's design-direction section, so a real port can lift them.
import { hex } from "@rune/ui";
import type { Child, Color, TextProps } from "@rune/ui";

// ── Colour: greys and one accent ────────────────────────────────────────────────────────────
export const C = {
  window: hex("#FFFFFF"),
  canvas: hex("#FAFAFA"),
  sidebar: hex("#F3F3F3"),
  well: hex("#F0F0F0"),
  block: hex("#E4E4E4"),
  line: hex("#E2E2E2"),
  lineStrong: hex("#C8C8C8"),
  scrim: hex("#9A9A9A"),
  ink: hex("#1C1C1C"),
  ink2: hex("#5F5F5F"),
  ink3: hex("#959595"),
  inverse: hex("#FFFFFF"),
  accent: hex("#6B4FBB"),
  accentSoft: hex("#EEEAF8"),
  accentLine: hex("#CFC4EE"),
};

// ── Type scale ──────────────────────────────────────────────────────────────────────────────
export const T = {
  display: { size: 24, weight: 600, color: C.ink } as TextProps,
  title: { size: 17, weight: 600, color: C.ink } as TextProps,
  headline: { size: 13, weight: 600, color: C.ink } as TextProps,
  body: { size: 13, color: C.ink } as TextProps,
  bodySecondary: { size: 13, color: C.ink2 } as TextProps,
  callout: { size: 12, color: C.ink } as TextProps,
  calloutSecondary: { size: 12, color: C.ink2 } as TextProps,
  caption: { size: 11, color: C.ink2 } as TextProps,
  label: { size: 10.5, weight: 600, color: C.ink3 } as TextProps,
  mono: { size: 11.5, mono: true, color: C.ink } as TextProps,
  number: { size: 26, weight: 600, color: C.ink, tabular: true } as TextProps,
};

// ── Primitives ──────────────────────────────────────────────────────────────────────────────

export function Label(p: { children: string }) {
  return <text {...T.label} noWrap>{p.children.toUpperCase()}</text>;
}

/** Wrapping text that takes its parent's width. */
export function P(p: { children: string; style?: TextProps; color?: Color }) {
  return <text {...(p.style ?? T.calloutSecondary)} {...(p.color !== undefined ? { color: p.color } : {})} w="full" wrap>{p.children}</text>;
}

export function Hairline() {
  return <box w="full" h={1} fill={C.line} />;
}

export function VLine() {
  return <box w={1} h="full" fill={C.line} />;
}

type Kind = "primary" | "secondary" | "ghost" | "disabled";

export function Btn(p: { children: string; kind?: Kind; small?: boolean; grow?: number }) {
  const kind = p.kind ?? "secondary";
  const fill = kind === "primary" ? C.accent : kind === "secondary" ? C.window : C.canvas;
  const color = kind === "primary" ? C.inverse : kind === "disabled" ? C.ink3 : C.ink;
  const h = p.small === true ? 26 : 32;
  return (
    <row h={h} px={p.small === true ? 10 : 14} center radius={8} fill={kind === "ghost" ? C.canvas : fill}
      border={kind === "primary" ? C.accent : kind === "ghost" ? C.canvas : C.lineStrong} borderWidth={1}
      {...(p.grow !== undefined ? { grow: p.grow } : {})}>
      <text size={p.small === true ? 12 : 13} weight={500} color={color} noWrap>{p.children}</text>
    </row>
  );
}

export function LinkText(p: { children: string }) {
  return <text size={12} weight={500} color={C.accent} noWrap>{p.children}</text>;
}

/** A small rounded tag. `accent` marks the one thing on a screen that wants attention. */
export function Pill(p: { children: string; accent?: boolean; outline?: boolean }) {
  const accent = p.accent === true;
  return (
    <row h={20} px={8} center radius={10} fill={accent ? C.accentSoft : p.outline === true ? C.window : C.well}
      border={accent ? C.accentLine : C.line} borderWidth={1}>
      <text size={10.5} weight={500} color={accent ? C.accent : C.ink2} noWrap>{p.children}</text>
    </row>
  );
}

export function Dot(p: { color?: Color; size?: number; ring?: boolean }) {
  const s = p.size ?? 8;
  return p.ring === true
    ? <box w={s} h={s} radius={s / 2} border={p.color ?? C.ink3} borderWidth={1.5} />
    : <box w={s} h={s} radius={s / 2} fill={p.color ?? C.ink3} />;
}

/** A letter tile standing in for an icon or avatar. */
export function Tile(p: { children: string; size?: number; accent?: boolean; dark?: boolean }) {
  const s = p.size ?? 28;
  const fill = p.accent === true ? C.window : p.dark === true ? C.ink : C.block;
  const color = p.accent === true ? C.accent : p.dark === true ? C.inverse : C.ink2;
  return (
    <row w={s} h={s} center radius={Math.round(s / 4)} fill={fill} border={p.accent === true ? C.accentLine : fill} borderWidth={1}>
      <text size={Math.round(s * 0.42)} weight={600} color={color}>{p.children}</text>
    </row>
  );
}

/** A grey bar standing in for text or an image in a wireframe. */
export function Bar(p: { w: number | "full"; h?: number; dark?: boolean }) {
  return <box w={p.w} h={p.h ?? 8} radius={4} fill={p.dark === true ? C.lineStrong : C.block} />;
}

export function Card(p: { children?: Child; pad?: number; gap?: number; grow?: number; w?: number | "full"; accent?: boolean; fill?: Color }) {
  return (
    <col w={p.w ?? "full"} pad={p.pad ?? 16} gap={p.gap ?? 12} radius={12}
      fill={p.fill ?? (p.accent === true ? C.accentSoft : C.window)}
      border={p.accent === true ? C.accentLine : C.line} borderWidth={1}
      {...(p.grow !== undefined ? { grow: p.grow, minW: 0 } : {})}>
      {p.children}
    </col>
  );
}

/** A fake text field. */
export function Field(p: { value?: string; placeholder?: string; mono?: boolean; focused?: boolean; trailing?: string; w?: number | "full" }) {
  const empty = p.value === undefined;
  return (
    <row w={p.w ?? "full"} h={34} px={12} align="center" gap={8} radius={8} fill={C.window}
      border={p.focused === true ? C.accent : C.lineStrong} borderWidth={p.focused === true ? 2 : 1}>
      <text size={13} mono={p.mono === true} color={empty ? C.ink3 : C.ink} noWrap truncate grow={1}>
        {empty ? (p.placeholder ?? "") : (p.value ?? "")}
      </text>
      {p.trailing !== undefined && <text {...T.caption} noWrap>{p.trailing}</text>}
    </row>
  );
}

/** A fake pop-up menu button. */
export function Select(p: { value: string; w?: number | "full" }) {
  return (
    <row w={p.w ?? "full"} h={32} px={12} align="center" gap={8} radius={8} fill={C.window} border={C.lineStrong} borderWidth={1}>
      <text size={13} color={C.ink} noWrap truncate grow={1}>{p.value}</text>
      <icon size={12} color={C.ink2}>{"chevron-down" as const}</icon>
    </row>
  );
}

export function Toggle(p: { on: boolean }) {
  return (
    <row w={30} h={18} radius={9} pad={2} fill={p.on ? C.accent : C.lineStrong} justify={p.on ? "end" : "start"}>
      <box w={14} h={14} radius={7} fill={C.window} />
    </row>
  );
}

export function Radio(p: { on: boolean }) {
  return p.on
    ? <row w={16} h={16} radius={8} center border={C.accent} borderWidth={5} fill={C.window} />
    : <box w={16} h={16} radius={8} border={C.lineStrong} borderWidth={1.5} fill={C.window} />;
}

export function Check(p: { on: boolean }) {
  return (
    <row w={16} h={16} radius={4} center fill={p.on ? C.accent : C.window} border={p.on ? C.accent : C.lineStrong} borderWidth={1.5}>
      {p.on && <text size={10} weight={700} color={C.inverse}>✓</text>}
    </row>
  );
}

/** Callout used to annotate a wireframe for the reviewer, not UI copy. */
export function Note(p: { n: number; children: string; w?: number }) {
  return (
    <row gap={6} align="start" {...(p.w !== undefined ? { w: p.w } : {})}>
      <row w={18} h={18} radius={9} center fill={C.ink}>
        <text size={10} weight={700} color={C.inverse}>{String(p.n)}</text>
      </row>
      <text size={11} color={C.ink2} grow={1} minW={0} wrap>{p.children}</text>
    </row>
  );
}

/** A horizontal meter: `value` of `max`, `width` wide. */
export function Meter(p: { value: number; max: number; width: number; accent?: boolean }) {
  const w = Math.max(2, Math.round((p.value / p.max) * p.width));
  return (
    <row w={p.width} h={8} radius={4} fill={C.well}>
      <box w={w} h={8} radius={4} fill={p.accent === true ? C.accent : C.lineStrong} />
    </row>
  );
}

// ── Window chrome ───────────────────────────────────────────────────────────────────────────

/** The window: a 38 pt title bar, then `children`. `title` sits centred. */
export function Window(p: { title?: string; children?: Child; toolbar?: Child }) {
  return (
    <col key="window" w="full" h="full" fill={C.window}>
      <row h={38} px={14} gap={8} align="center" fill={C.sidebar}>
        <Dot color={C.lineStrong} size={11} />
        <Dot color={C.lineStrong} size={11} />
        <Dot color={C.lineStrong} size={11} />
        <row grow={1} justify="center">
          <text size={12} weight={600} color={C.ink2}>{p.title ?? "Discobox"}</text>
        </row>
        <row w={160} justify="end" gap={8}>{p.toolbar}</row>
      </row>
      <Hairline />
      <row grow={1} minH={0} w="full">{p.children}</row>
    </col>
  );
}

export type NavItem = { glyph: string; title: string; count?: string; selected?: boolean; dim?: boolean };

/** The proposed sidebar: computer switcher, primary nav, then a contextual list. */
export function Sidebar(p: { nav: NavItem[]; children?: Child; computer?: string }) {
  return (
    <col w={232} h="full" fill={C.sidebar} px={10} pt={12} pb={10} gap={14}>
      <row h={34} px={8} gap={8} align="center" radius={8} fill={C.window} border={C.line} borderWidth={1}>
        <Dot color={C.accent} size={7} />
        <text size={12} weight={600} color={C.ink} grow={1} noWrap truncate>{p.computer ?? "studio-mac"}</text>
        <icon size={11} color={C.ink3}>{"chevron-down" as const}</icon>
      </row>
      <col gap={2}>
        {p.nav.map((n) => (
          <row h={30} px={8} gap={10} align="center" radius={7} fill={n.selected === true ? C.window : C.sidebar}
            border={n.selected === true ? C.line : C.sidebar} borderWidth={1}>
            <row w={18} h={18} center radius={5} fill={n.selected === true ? C.accentSoft : C.block}>
              <text size={9.5} weight={700} color={n.selected === true ? C.accent : C.ink2}>{n.glyph}</text>
            </row>
            <text size={13} weight={n.selected === true ? 600 : 400} color={n.dim === true ? C.ink3 : C.ink} grow={1} noWrap>{n.title}</text>
            {n.count !== undefined && <text size={11} weight={600} color={n.count.startsWith("!") ? C.accent : C.ink3}>{n.count.replace("!", "")}</text>}
          </row>
        ))}
      </col>
      <col grow={1} minH={0} gap={6}>{p.children}</col>
    </col>
  );
}

/** A modal sheet: the window greyed out behind a centred card. */
export function Sheet(p: { w: number; children?: Child }) {
  return (
    <col key="scrim" w="full" h="full" fill={C.scrim} center>
      <col w={p.w} radius={14} fill={C.window} border={C.lineStrong} borderWidth={1} clip>
        {p.children}
      </col>
    </col>
  );
}

/** A scene caption strip under the wireframe: what the reviewer is looking at. */
export function Frame(p: { caption: string; notes?: string[]; children?: Child }) {
  return (
    <col key="frame" w="full" h="full" fill={C.block}>
      <col grow={1} minH={0} w="full">{p.children}</col>
      <row w="full" px={16} py={10} gap={18} align="start" fill={C.ink}>
        <text size={11.5} weight={600} color={C.inverse} noWrap>{p.caption}</text>
        {(p.notes ?? []).map((note, i) => (
          <row gap={6} align="start" shrink={1} minW={0}>
            <row w={16} h={16} radius={8} center fill={C.inverse}>
              <text size={9.5} weight={700} color={C.ink}>{String(i + 1)}</text>
            </row>
            <text size={11} color={C.block} shrink={1} wrap>{note}</text>
          </row>
        ))}
      </row>
    </col>
  );
}
