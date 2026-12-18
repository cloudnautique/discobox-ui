import type { Child, IconName } from "@rune/ui";
import { CALLOUT, T } from "./text";

/** Your message in a chat: right-aligned, tinted, wrapping. Plain text, never a control. */
export function Bubble(p: { k: string; text: string; when: string }) {
  return (
    <row key={p.k} w="full" justify="end">
      <col maxW={560} px={14} py={9} radius={14} fill="selection" role="group" label={`You, ${p.when}: ${p.text}`}>
        <text size={13.5} color="text" wrap selectable>{p.text}</text>
      </col>
    </row>
  );
}

/** A quiet time over the lines that follow: *Today, 14:02*. */
export function TimeLine(p: { k: string; text: string }) {
  return (
    <row key={p.k} w="full" center pt={6}>
      <text {...T.caption} role="heading" label={p.text}>{p.text}</text>
    </row>
  );
}

/** A line that opens what it folds: an icon or a check, its words, a caption, and a chevron. The
 * whole line is a button. `rule` draws hairlines either side, for a fold across the chat. */
export function FoldLine(p: { k: string; glyph: IconName; text: string; caption?: string; open: boolean; rule?: boolean; onPress: () => void }) {
  const label = [p.text, p.caption].filter((x) => x !== undefined && x !== "").join(", ");
  const line = (
    <row key={p.k} h={24} px={6} gap={7} align="center" radius={6} role="button" label={`${label}, ${p.open ? "expanded" : "collapsed"}`}
      focusable cursor="pointer" hover="hover" onPress={p.onPress}>
      <icon size={13} color="text-secondary">{p.glyph}</icon>
      <text size={12.5} weight={500} color="text-secondary" noWrap>{p.text}</text>
      {p.caption !== undefined && p.caption !== "" && <text {...T.caption} noWrap>{p.caption}</text>}
      <icon size={11} color="text-tertiary">{p.open ? ("chevron-down" as const) : ("chevron-right" as const)}</icon>
    </row>
  );
  if (p.rule !== true) return line;
  return (
    <row w="full" gap={10} align="center">
      <box grow={1} h={1} fill="border" />
      {line}
      <box grow={1} h={1} fill="border" />
    </row>
  );
}

/** One timed line in an opened fold: *07:52  CI passed on #421*. */
export function TimedRow(p: { k: string; when: string; text: string }) {
  return (
    <row key={p.k} w="full" gap={12} align="start" py={3}>
      <text {...CALLOUT} color="text-secondary" tabular w={40} noWrap>{p.when}</text>
      <text {...CALLOUT} grow={1} minW={0} wrap>{p.text}</text>
    </row>
  );
}

/** The manager's side of the chat: its avatar, then what it said. */
export function Said(p: { k: string; avatar: Child; children?: Child }) {
  return (
    <row key={p.k} w="full" gap={12} align="start">
      <col w={28}>{p.avatar}</col>
      <col grow={1} minW={0} gap={8}>{p.children}</col>
    </row>
  );
}
