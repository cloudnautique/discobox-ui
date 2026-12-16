import type { Child } from "@rune/ui";
import { T } from "./text";

/** A 44 px line in a list card: a lead (an avatar), a semibold name, a status after it, and a
 * quiet note on the right. The whole line is a button. */
export function QuietLine(p: { k: string; lead: Child; name: string; status: string; note?: string; onPress: () => void }) {
  return (
    <row key={p.k} w="full" h={44} px={14} gap={12} align="center" radius={8} role="button"
      label={[p.name, p.status, p.note].filter((x) => x !== undefined && x !== "").join(", ")}
      focusable cursor="pointer" hover="hover" onPress={p.onPress}>
      {p.lead}
      <text size={13} weight={600} color="text" noWrap truncate shrink minW={0}>{p.name}</text>
      <text {...T.caption} grow={1} minW={0} noWrap truncate>{p.status}</text>
      {p.note !== undefined && <text {...T.caption} noWrap>{p.note}</text>}
    </row>
  );
}

/** A row that opens a page: an icon, a name over a caption, an optional action, and a chevron. */
export function ChevronRow(p: { k: string; icon: "computer"; title: string; caption: string; action?: Child; onPress: () => void }) {
  return (
    <row key={p.k} w="full" minH={52} px={14} py={8} gap={12} align="center" radius={8} role="button"
      label={`${p.title}: ${p.caption}`} focusable cursor="pointer" hover="hover" onPress={p.onPress}>
      <icon size={16} color="text-secondary">{p.icon}</icon>
      <col grow={1} minW={0} gap={2}>
        <text size={13} weight={500} color="text" noWrap truncate>{p.title}</text>
        {/* The caption wraps rather than cut: beside *Review* it holds the reason for the button. */}
        <text {...T.caption} wrap>{p.caption}</text>
      </col>
      {p.action}
      <icon size={14} color="text-tertiary">{"chevron-right" as const}</icon>
    </row>
  );
}
