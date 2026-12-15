import type { Child } from "@rune/ui";
import { Card } from "./cards";
import { CALLOUT, T } from "./text";

type EmptyProps =
  | { variant: "centered"; title: string; children?: Child }
  | { variant: "card"; title: string; children?: string }
  | { variant: "inline"; children: string };

/** A message for an empty or loading surface, with optional actions in a centered list. */
export function Empty(p: EmptyProps) {
  if (p.variant === "card") {
    return (
      <Card variant="outlined" pad={20}>
        <text size={13} weight={600} color="text">{p.title}</text>
        {p.children !== undefined && <text {...T.caption} wrap>{p.children}</text>}
      </Card>
    );
  }
  if (p.variant === "inline") {
    return <row px={8} py={4} w="full"><text {...T.caption} color="text-tertiary" grow={1} wrap>{p.children}</text></row>;
  }
  return (
    <col w="full" pad={16} gap={8} center>
      <text {...CALLOUT} color="text-secondary" maxLines={4}>{p.title}</text>
      {p.children}
    </col>
  );
}
