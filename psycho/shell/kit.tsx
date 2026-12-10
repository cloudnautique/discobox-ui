// The new shell's small pieces, in the app's palette roles (docs/design/new-shell/DESIGN.md:
// greys plus the accent; the wireframes' tokens become `theme::Palette` roles).
import type { Child, Color, TextProps } from "@rune/ui";
import type { BoxItem } from "../model";

export const T = {
  caption: { size: 11, color: "text-secondary" } as TextProps,
  label: { size: 10.5, weight: 600, color: "text-tertiary" } as TextProps,
};

/** A section's small heading, in capitals. */
export function Label(p: { children: string }) {
  return <text {...T.label} role="heading" label={p.children} noWrap>{p.children.toUpperCase()}</text>;
}

export function Dot(p: { color?: Color; size?: number; ring?: boolean }) {
  const s = p.size ?? 8;
  return p.ring === true
    ? <box w={s} h={s} radius={s / 2} border={p.color ?? "text-tertiary"} borderWidth={1.5} />
    : <box w={s} h={s} radius={s / 2} fill={p.color ?? "text-tertiary"} />;
}

/** The status light: `attention` is the accent, `done` (running) is green, `idle` (stopped) a
 * hollow ring, and `working` the app's working orbit. */
export function Light(p: { state: "attention" | "working" | "done" | "idle"; animate?: boolean }) {
  if (p.state === "attention") return <Dot color="accent" />;
  if (p.state === "working") return <statusLight light="on" working animate={p.animate !== false} />;
  if (p.state === "done") return <Dot color="success" />;
  return <Dot ring />;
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

/** The shell's small button: primary (accent), secondary (outlined) or ghost. */
export function Btn(p: { k: string; children: string; kind?: Kind; disabled?: boolean; help?: string; onPress?: () => void }) {
  const kind = p.kind ?? "secondary";
  const off = p.disabled === true || p.onPress === undefined;
  const fill = kind === "primary" ? "accent" : kind === "secondary" ? "surface" : "canvas";
  return (
    <row key={p.k} h={26} px={10} center radius={8} fill={fill}
      border={kind === "primary" ? "accent" : kind === "ghost" ? "canvas" : "border"} borderWidth={1}
      opacity={off ? 0.45 : 1} role="button" label={p.children} focusable={!off} disabled={off}
      {...(p.help !== undefined ? { help: p.help } : {})}
      {...(off ? {} : { cursor: "pointer" as const, hover: kind === "primary" ? "accent-hover" as const : "hover" as const, onPress: p.onPress })}>
      <text size={12} weight={500} color={kind === "primary" ? "on-accent" : "text"} noWrap>{p.children}</text>
    </row>
  );
}

/** A square tile with two letters. */
export function Tile(p: { children: string; size?: number; dark?: boolean }) {
  const s = p.size ?? 28;
  const fill = p.dark === true ? "text" : "hover";
  return (
    <row w={s} h={s} center radius={Math.round(s / 4)} fill={fill}>
      <text size={Math.round(s * 0.42)} weight={600} color={p.dark === true ? "canvas" : "text-secondary"}>{p.children}</text>
    </row>
  );
}

/** One pill of the pill bar. `hot` is the accent one. */
export function Pill(p: { k: string; text: string; hot?: boolean; onPress: () => void }) {
  const hot = p.hot === true;
  return (
    <row key={p.k} h={24} px={9} gap={5} align="center" radius={12} fill={hot ? "selection" : "surface"}
      border={hot ? "accent" : "border"} borderWidth={1} role="button" label={p.text} cursor="pointer" focusable
      hover={hot ? "selection" : "hover"} onPress={p.onPress}>
      {hot && <Dot color="accent" size={6} />}
      <text {...T.caption} color={hot ? "accent" : "text"} weight={hot ? 600 : 400} noWrap>{p.text}</text>
    </row>
  );
}

export function Hairline() {
  return <box w="full" h={1} fill="border" />;
}

export type { Child };
