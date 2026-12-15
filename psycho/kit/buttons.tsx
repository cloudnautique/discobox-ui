import type { IconName } from "@rune/ui";
import { CALLOUT, CALLOUT_MEDIUM, CAPTION, CAPTION_SEMIBOLD } from "./text";

type Press = () => void;
type ButtonBase = { key: string; disabled?: boolean };
type ButtonProps = ButtonBase & (
  | { variant?: "compact" | "prominent"; title: string; onPress: Press; help?: string; opacity?: number }
  | { variant: "menu"; title: string; onPress: Press; opacity?: number }
  | { variant: "icon"; glyph: IconName; help: string; onPress: Press; on?: boolean }
  | { variant: "rail"; glyph: IconName; label: string; help: string; caption?: string; onPress: Press }
  | { variant: "primary" | "secondary" | "ghost"; title: string; onPress?: Press; help?: string; label?: string }
);

/** A compact, menu, icon, rail (an icon over a caption, as wide as its rail), or 30-point action button with the corresponding focus and press behavior. */
export function Button(p: ButtonProps) {
  if (p.variant === "icon") {
    return (
      <row key={p.key} w={26} h={24} center radius={5} {...(p.on === true ? { fill: "selection" as const, selected: true } : {})} hover="hover" cursor="pointer" focusable role="button"
        label={p.help} help={p.help} disabled={p.disabled === true} onPress={p.onPress}
        {...(p.disabled === true && { opacity: 0.45 })}>
        <icon size={15} color={p.on === true ? "text" : "text-secondary"}>{p.glyph}</icon>
      </row>
    );
  }
  if (p.variant === "rail") {
    return (
      <col key={p.key} w="full" h={40} gap={3} center radius={6} hover="hover" cursor="pointer" focusable role="button"
        label={p.label} help={p.help} helpSide="left" disabled={p.disabled === true} onPress={p.onPress}>
        <icon size={15} color="text-secondary">{p.glyph}</icon>
        {p.caption !== undefined && <text {...CAPTION} noWrap>{p.caption}</text>}
      </col>
    );
  }
  if (p.variant === "menu") {
    return (
      <row key={p.key} h={24} pl={9} pr={6} gap={6} align="center" radius={6} fill="surface" border="border"
        borderWidth={1} hover="hover" cursor="pointer" focusable role="button" label={p.title}
        disabled={p.disabled === true} onPress={p.onPress} {...(p.opacity !== undefined && { opacity: p.opacity })}>
        <text {...CALLOUT} noWrap>{p.title}</text>
        <icon size={11} color="text-secondary">{"chevron-down" as const}</icon>
      </row>
    );
  }
  if (p.variant === "primary" || p.variant === "secondary" || p.variant === "ghost") {
    const kind = p.variant;
    const off = p.disabled === true || p.onPress === undefined;
    const look = kind === "primary"
      ? { fill: "text" as const }
      : kind === "secondary"
        ? { fill: "surface" as const, border: "border" as const, borderWidth: 0.5, shadow: "control" as const }
        : {};
    return (
      <row key={p.key} h={30} px={13} center radius={8} {...look}
        opacity={off ? 0.45 : 1} role="button" label={p.label ?? p.title} focusable={!off} disabled={off}
        {...(p.help !== undefined ? { help: p.help } : {})}
        {...(off ? {} : { cursor: "pointer" as const, hover: kind === "primary" ? "text" as const : "hover" as const, onPress: p.onPress })}>
        <text size={13} weight={500} color={kind === "primary" ? "on-accent" : kind === "ghost" ? "text-secondary" : "text"} noWrap>{p.title}</text>
      </row>
    );
  }
  const extra = { ...(p.help !== undefined && { help: p.help }), ...("opacity" in p && p.opacity !== undefined && { opacity: p.opacity }) };
  if (p.variant === "prominent") {
    return (
      <row key={p.key} h={24} px={10} align="center" radius={6} fill="accent" hover="accent-hover" cursor="pointer"
        focusable role="button" label={p.title} disabled={p.disabled === true} onPress={p.onPress} {...extra}>
        <text {...CALLOUT_MEDIUM} color="on-accent" noWrap>{p.title}</text>
      </row>
    );
  }
  return (
    <row key={p.key} h={24} px={10} align="center" radius={6} fill="surface" border="border" borderWidth={1}
      hover="hover" cursor="pointer" focusable role="button" label={p.title} disabled={p.disabled === true}
      onPress={p.onPress} {...extra}>
      <text {...CALLOUT_MEDIUM} noWrap>{p.title}</text>
    </row>
  );
}

/** An accent link at shell or compact caption size. */
export function Link(p: { k?: string; children: string; onPress: Press; variant?: "caption" }) {
  if (p.variant === "caption") {
    return (
      <text {...CAPTION_SEMIBOLD} color="accent" role="link" label={p.children} cursor="pointer" focusable onPress={p.onPress}>{p.children}</text>
    );
  }
  return (
    <row key={p.k} role="link" label={p.children} cursor="pointer" focusable onPress={p.onPress}>
      <text size={12} weight={500} color="accent" noWrap>{p.children}</text>
    </row>
  );
}
