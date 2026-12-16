import type { IconName } from "@rune/ui";
import { T } from "./text";

/** One row of a feed of outcomes: an icon tile (`accent` while new, else `text-secondary`), a line
 * whose name or title is the only semibold part, an optional second line and when. A row with
 * `onPress` is a button; without, it is only read. */
export function OutcomeRow(p: {
  k: string;
  icon: IconName;
  lead?: string;
  strong?: string;
  rest?: string;
  sub?: string;
  when: string;
  fresh: boolean;
  onPress?: () => void;
}) {
  const label = [(p.lead ?? "") + (p.strong ?? "") + (p.rest ?? ""), p.sub, p.when].filter((x) => x !== undefined && x !== "").join(", ");
  const runs = [
    ...(p.lead !== undefined ? [{ text: p.lead, weight: 400, color: "text" as const }] : []),
    ...(p.strong !== undefined ? [{ text: p.strong, weight: 600, color: "text" as const }] : []),
    ...(p.rest !== undefined ? [{ text: p.rest, weight: 400, color: "text" as const }] : []),
  ];
  const body = (
    <>
      <row w={28} h={28} radius={8} center fill="selection"><icon size={15} color={p.fresh ? "accent" : "text-secondary"}>{p.icon}</icon></row>
      <col grow={1} minW={0} gap={1}>
        <rich w="full" size={13} noWrap truncate>{runs}</rich>
        {p.sub !== undefined && <text size={12} color="text-secondary" noWrap truncate>{p.sub}</text>}
      </col>
      <text {...T.caption} noWrap>{p.when}</text>
    </>
  );
  return p.onPress !== undefined ? (
    <row key={p.k} w="full" minH={38} py={4} gap={10} align="center" radius={8} role="button" label={label} focusable cursor="pointer" hover="hover" onPress={p.onPress}>{body}</row>
  ) : (
    <row key={p.k} w="full" minH={38} py={4} gap={10} align="center" role="group" label={label}>{body}</row>
  );
}
