// The onboarding prototype's small controls and tokens, lifted from the wireframe kit
// (design/onboarding/kit.tsx, docs/design/onboarding/README.md → Design direction). Greys plus
// one accent; light only for now.
import { dispatch } from "@app";
import { hex } from "@rune/ui";
import type { Child, Color, TextProps } from "@rune/ui";
import type { Op } from "../model";

export const C = {
  window: hex("#FFFFFF"),
  canvas: hex("#FAFAFA"),
  sidebar: hex("#F3F3F3"),
  well: hex("#F0F0F0"),
  block: hex("#E4E4E4"),
  line: hex("#E2E2E2"),
  lineStrong: hex("#C8C8C8"),
  ink: hex("#1C1C1C"),
  ink2: hex("#5F5F5F"),
  ink3: hex("#959595"),
  inverse: hex("#FFFFFF"),
  accent: hex("#6B4FBB"),
  accentSoft: hex("#EEEAF8"),
  accentLine: hex("#CFC4EE"),
  hover: hex("#EDEDED"),
  accentHover: hex("#5A40A8"),
};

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

/** A press handler that sends `op` to the prototype. */
export function go(op: Op) {
  return () => dispatch({ type: "proto", op });
}

export function P(p: { children: string; style?: TextProps; color?: Color }) {
  return <text {...(p.style ?? T.calloutSecondary)} {...(p.color !== undefined ? { color: p.color } : {})} w="full" wrap>{p.children}</text>;
}

export function Label(p: { children: string }) {
  return <text {...T.label} noWrap>{p.children.toUpperCase()}</text>;
}

export function Hairline() {
  return <box w="full" h={1} fill={C.line} />;
}

export function VLine() {
  return <box w={1} h="full" fill={C.line} />;
}

type Kind = "primary" | "secondary" | "ghost";

export function Btn(p: { k: string; children: string; kind?: Kind; small?: boolean; disabled?: boolean; onPress?: () => void }) {
  const kind = p.kind ?? "secondary";
  const off = p.disabled === true || p.onPress === undefined;
  const fill = kind === "primary" ? C.accent : kind === "secondary" ? C.window : C.canvas;
  return (
    <row key={p.k} h={p.small === true ? 26 : 32} px={p.small === true ? 10 : 14} center radius={8} fill={fill}
      border={kind === "primary" ? C.accent : kind === "ghost" ? C.canvas : C.lineStrong} borderWidth={1}
      opacity={off ? 0.45 : 1} role="button" label={p.children} focusable={!off} disabled={off}
      {...(off ? {} : { cursor: "pointer" as const, hover: kind === "primary" ? C.accentHover : C.hover, onPress: p.onPress })}>
      <text size={p.small === true ? 12 : 13} weight={500} color={kind === "primary" ? C.inverse : C.ink} noWrap>{p.children}</text>
    </row>
  );
}

export function Link(p: { k: string; children: string; onPress: () => void }) {
  return (
    <row key={p.k} role="link" label={p.children} cursor="pointer" focusable onPress={p.onPress}>
      <text size={12} weight={500} color={C.accent} noWrap>{p.children}</text>
    </row>
  );
}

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

/** The status light: `attention`, `working`, `idle` or `done`. */
export function Light(p: { state: string }) {
  if (p.state === "attention" || p.state === "waiting") return <Dot color={C.accent} />;
  if (p.state === "working") return <spinner size={12} />;
  if (p.state === "done") return <Dot color={C.ink} />;
  return <Dot ring />;
}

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

export function Card(p: { children?: Child; pad?: number; gap?: number; grow?: number; accent?: boolean; fill?: Color }) {
  return (
    <col w={p.grow !== undefined ? 1 : "full"} pad={p.pad ?? 16} gap={p.gap ?? 12} radius={12}
      fill={p.fill ?? (p.accent === true ? C.accentSoft : C.window)}
      border={p.accent === true ? C.accentLine : C.line} borderWidth={1}
      {...(p.grow !== undefined ? { grow: p.grow, minW: 0 } : {})}>
      {p.children}
    </col>
  );
}

export function Radio(p: { on: boolean }) {
  return p.on
    ? <row w={16} h={16} radius={8} border={C.accent} borderWidth={5} fill={C.window} />
    : <box w={16} h={16} radius={8} border={C.lineStrong} borderWidth={1.5} fill={C.window} />;
}

export function Check(p: { on: boolean }) {
  return (
    <row w={16} h={16} radius={4} center fill={p.on ? C.accent : C.window} border={p.on ? C.accent : C.lineStrong} borderWidth={1.5}>
      {p.on && <text size={10} weight={700} color={C.inverse}>✓</text>}
    </row>
  );
}

export function Toggle(p: { k: string; on: boolean; label: string; onPress?: () => void; disabled?: boolean }) {
  const off = p.disabled === true || p.onPress === undefined;
  return (
    <row key={p.k} gap={10} align="center" role="switch" label={p.label} selected={p.on} disabled={off} opacity={off ? 0.5 : 1}
      {...(off ? {} : { cursor: "pointer" as const, focusable: true, onPress: p.onPress })}>
      <row w={30} h={18} radius={9} pad={2} fill={p.on ? C.accent : C.lineStrong} justify={p.on ? "end" : "start"}>
        <box w={14} h={14} radius={7} fill={C.window} />
      </row>
      <text {...T.callout}>{p.label}</text>
    </row>
  );
}

/** A pressable checkbox row. */
export function CheckRow(p: { k: string; on: boolean; label: string; onPress: () => void }) {
  return (
    <row key={p.k} gap={8} align="center" role="checkbox" label={p.label} selected={p.on} cursor="pointer" focusable onPress={p.onPress}>
      <Check on={p.on} />
      <text {...T.callout} color={p.on ? C.ink : C.ink2}>{p.label}</text>
    </row>
  );
}

export function Meter(p: { value: number; max: number; width: number }) {
  const w = Math.max(2, Math.round((p.value / p.max) * p.width));
  return (
    <row w={p.width} h={8} radius={4} fill={C.well}>
      <box w={w} h={8} radius={4} fill={C.lineStrong} />
    </row>
  );
}
