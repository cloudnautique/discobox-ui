// The new shell's small pieces, in the app's palette roles (docs/design/new-shell/DESIGN.md:
// greys plus the accent; the wireframes' tokens become `theme::Palette` roles).
import { hex } from "@rune/ui";
import type { Child } from "@rune/ui";
import type { Avatar as AvatarModel } from "../model";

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

export function Hairline() {
  return <box w="full" h={1} fill="border" />;
}

export type { Child };
