// The sidebar's usage card pieces (docs/design/act5/SPEC.md §1): a row per agent and the rest line.
import type { AgentKind, UsageRestAgent } from "../model";
import { Avatar } from "./avatar";

/** One agent: its glyph (22), name, value (*81% 5h*) and a 4 px meter; when close, the value is
 * semibold in `text`, the meter `warning`, and the note (*resets in 40 min*) shows under it. */
export function UsageAgentRow(p: {
  k: string; agent: AgentKind; name: string; percent: string; window: string; used: number; close: boolean; note?: string;
}) {
  return (
    <row key={p.k} w="full" gap={9} align="start">
      <Avatar agent={p.agent} name={p.name} size={22} />
      <col grow={1} minW={0} gap={5}>
        <row w="full" gap={8} align="center">
          <text size={12} weight={500} color="text" grow={1} minW={0} noWrap truncate>{p.name}</text>
          <row gap={4} align="center">
            <text size={12} tabular weight={p.close ? 600 : 400} color={p.close ? "text" : "text-secondary"} noWrap>{p.percent}</text>
            {p.window !== "" && <text size={12} color="text-secondary" noWrap>{p.window}</text>}
          </row>
        </row>
        <row w="full" h={4} radius={2} fill="selection" clip>
          {p.percent !== "—" && <box h={4} radius={2} w={`${Math.max(2, Math.round(p.used * 100))}%`} fill={p.close ? "warning" : "accent"} />}
        </row>
        {p.note !== undefined && <text size={11.5} color="text-secondary" noWrap truncate>{p.note}</text>}
      </col>
    </row>
  );
}

/** The agents past the first two: a 0.5 px rule, up to three glyphs at 16 overlapping by 5 (an
 * agent without a glyph shows its initials), the words (semibold `text` when one is close) and a
 * chevron. */
export function UsageRestLine(p: { agents: UsageRestAgent[]; text: string; close: boolean }) {
  return (
    <col key="usage-rest" w="full" gap={9}>
      <box w="full" h={0.5} fill="border" />
      <row w="full" gap={8} align="center">
        <row align="center">
          {p.agents.map((a, i) => <row key={`usage-rest-${i}`} {...(i > 0 ? { ml: -5 } : {})}><Avatar agent={a.agent} name={a.name} size={16} /></row>)}
        </row>
        <text size={11.5} weight={p.close ? 600 : 400} color={p.close ? "text" : "text-secondary"} grow={1} minW={0} noWrap truncate>{p.text}</text>
        <icon size={10} color="text-secondary">{"chevron-right" as const}</icon>
      </row>
    </col>
  );
}
