// The new shell's small pieces, in the app's palette roles (docs/design/new-shell/DESIGN.md:
// greys plus the accent; the wireframes' tokens become `theme::Palette` roles).
import { hex } from "@rune/ui";
import type { Child, Color, TextProps } from "@rune/ui";
import type { Avatar as AvatarModel, BoxItem } from "../model";

export const T = {
  caption: { size: 11.5, color: "text-secondary" } as TextProps,
  label: { size: 12, weight: 600, color: "text-tertiary" } as TextProps,
};

/** A section's small heading, in sentence case. */
export function Label(p: { children: string }) {
  return <text {...T.label} role="heading" label={p.children} noWrap>{p.children}</text>;
}

/** A manager's hue and the tint its workers wear (docs/design/act4/tokens.json, `managerHue`). */
const HUES: Record<string, { base: string; tint: string }> = {
  violet: { base: "#6a46e0", tint: "#7a62b8" },
  orchid: { base: "#9b3fd6", tint: "#7a62b8" },
  teal: { base: "#2f7f74", tint: "#3f7d74" },
  ember: { base: "#b4541c", tint: "#9a5a34" },
};
const HARNESS_HUE = "#b0532f";

/** A rounded square with initials: a manager in its hue, a worker in the hue's tint, a harness in
 * its own colour, any other box neutral. Decorative: the name always sits beside it. */
export function Avatar(p: { avatar?: AvatarModel; initials?: string; size?: number; harness?: boolean }) {
  const size = p.size ?? 26;
  const initials = p.initials ?? p.avatar?.initials ?? "";
  const hue = p.avatar !== undefined ? HUES[p.avatar.hue] : undefined;
  const fill = p.harness === true ? hex(HARNESS_HUE) : hue !== undefined ? hex(p.avatar!.kind === "worker" ? hue.tint : hue.base) : undefined;
  return (
    <row w={size} h={size} center radius={Math.round(size * 0.3)} role="none" {...(fill !== undefined ? { fill } : { fill: "selection" as const })}>
      <text size={Math.round(size * 0.38)} weight={700} color={fill !== undefined ? hex("#ffffff") : "text-secondary"} noWrap>{initials}</text>
    </row>
  );
}

/** The count badge: the disco gradient's solid stand-in with dark digits, a soft glow; hidden at zero. */
/** The disco gradient (docs/design/act4/DESIGN.md): 135°, magenta, violet, gold. A script's stops are
 * spaced evenly, so the violet sits at 50% where the doc has 48%. */
export const DISCO = [hex("#f45cff"), hex("#a77bff"), hex("#ffc95c")];

export function Badge(p: { count: number }) {
  if (p.count <= 0) return <box />;
  return (
    <row h={18} minW={18} px={6} center radius={9} fill="badge-solid" gradient={DISCO} angle={135} shadow="badge-glow" role="none">
      <text size={11} weight={600} color={hex("#1d1424")} tabular noWrap>{String(p.count)}</text>
    </row>
  );
}

/** A nav row: a 16 px icon, a 13 medium label; selected is the `selection` fill. */
export function NavRow(p: { k: string; icon: "home" | "inbox" | "sparkles" | "gear" | "key"; label: string; selected?: boolean; note?: string; hot?: boolean; onPress: () => void }) {
  const on = p.selected === true;
  return (
    <row key={p.k} h={30} px={8} gap={10} align="center" radius={8} {...(on ? { fill: "selection" as const } : {})}
      role="button" label={p.note !== undefined ? `${p.label}: ${p.note}` : p.label} selected={on} cursor="pointer" focusable
      hover={on ? "selection" : "hover"} onPress={p.onPress}>
      <icon size={16} color="text-secondary">{p.icon}</icon>
      <text size={13} weight={500} color="text" grow={1} noWrap>{p.label}</text>
      {p.note !== undefined && <text size={11.5} weight={p.hot === true ? 600 : 400} color={p.hot === true ? "accent" : "text-tertiary"} noWrap>{p.note}</text>}
    </row>
  );
}

export function Dot(p: { color?: Color; size?: number; ring?: boolean }) {
  const s = p.size ?? 8;
  return p.ring === true
    ? <box w={s} h={s} radius={s / 2} border={p.color ?? "text-tertiary"} borderWidth={1.5} />
    : <box w={s} h={s} radius={s / 2} fill={p.color ?? "text-tertiary"} />;
}

/** The status light (docs/design/act4/DESIGN.md): `attention` is the still, glowing needs-you dot,
 * `done` (running) a solid green one, `idle` (stopped) a ring, and `working` a green dot whose
 * halos breathe while `animate` is on. */
export function Light(p: { state: "attention" | "working" | "done" | "idle"; animate?: boolean }) {
  if (p.state === "attention") return <statusLight light="attention" />;
  if (p.state === "working") return <statusLight light="on" working animate={p.animate !== false} />;
  if (p.state === "done") return <statusLight light="on" />;
  return <statusLight light="off" />;
}

/** A box needs you when it is waiting for you or has failed (`boxAttention`). */
export function boxAttention(b: BoxItem): boolean {
  return b.light === "attention" || b.light === "error";
}

export function boxRunning(b: BoxItem): boolean {
  return b.lifecycle === "running";
}

export function Link(p: { k: string; children: string; onPress: () => void }) {
  return (
    <row key={p.k} role="link" label={p.children} cursor="pointer" focusable onPress={p.onPress}>
      <text size={12} weight={500} color="accent" noWrap>{p.children}</text>
    </row>
  );
}

type Kind = "primary" | "secondary" | "ghost";

/** The shell's button, 30 tall: primary (the text colour as fill, one per surface), secondary (a
 * raised surface with a hairline ring) or ghost (no fill). */
export function Btn(p: { k: string; children: string; kind?: Kind; disabled?: boolean; help?: string; label?: string; onPress?: () => void }) {
  const kind = p.kind ?? "secondary";
  const off = p.disabled === true || p.onPress === undefined;
  const look = kind === "primary"
    ? { fill: "text" as const }
    : kind === "secondary"
      ? { fill: "surface" as const, border: "border" as const, borderWidth: 0.5, shadow: "control" as const }
      : {};
  return (
    <row key={p.k} h={30} px={13} center radius={8} {...look}
      opacity={off ? 0.45 : 1} role="button" label={p.label ?? p.children} focusable={!off} disabled={off}
      {...(p.help !== undefined ? { help: p.help } : {})}
      {...(off ? {} : { cursor: "pointer" as const, hover: kind === "primary" ? "text" as const : "hover" as const, onPress: p.onPress })}>
      <text size={13} weight={500} color={kind === "primary" ? "on-accent" : kind === "ghost" ? "text-secondary" : "text"} noWrap>{p.children}</text>
    </row>
  );
}

/** A rounded square with letters, for a harness or a card. */
export function Tile(p: { children: string; size?: number; dark?: boolean }) {
  const s = p.size ?? 28;
  const fill = p.dark === true ? "text" : "selection";
  return (
    <row w={s} h={s} center radius={Math.round(s * 0.3)} fill={fill} role="none">
      <text size={Math.round(s * 0.4)} weight={600} color={p.dark === true ? "canvas" : "text-secondary"}>{p.children}</text>
    </row>
  );
}

/** A chip: 24 tall, `selection` fill, 12 medium. `hot` (something needs you) is the accent. */
export function Pill(p: { k: string; text: string; hot?: boolean; onPress: () => void }) {
  const hot = p.hot === true;
  return (
    <row key={p.k} h={24} px={9} gap={6} align="center" radius={7} fill="selection"
      role="button" label={p.text} cursor="pointer" focusable hover="hover" onPress={p.onPress}>
      {hot && <Dot color="activity-attention" size={6} />}
      <text size={12} weight={hot ? 600 : 500} color={hot ? "accent" : "text"} noWrap>{p.text}</text>
    </row>
  );
}

export function Hairline() {
  return <box w="full" h={1} fill="border" />;
}

export type { Child };
