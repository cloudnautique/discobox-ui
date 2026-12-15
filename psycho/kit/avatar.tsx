import { hex } from "@rune/ui";
import type { AgentKind, Avatar as AvatarModel } from "../model";

/** A manager's hue and the tint its workers wear (docs/design/act4/tokens.json, `managerHue`). */
const HUES: Record<string, { base: string; tint: string }> = {
  violet: { base: "#6a46e0", tint: "#7a62b8" },
  orchid: { base: "#9b3fd6", tint: "#7a62b8" },
  teal: { base: "#2f7f74", tint: "#3f7d74" },
  ember: { base: "#b4541c", tint: "#9a5a34" },
};
/** Each agent's colour, the same in light and dark (docs/design/act5/tokens.json, `harnessHue`). */
const AGENT_HUES: Record<Exclude<AgentKind, "other">, string> = {
  claude: "#b0532f",
  codex: "#2f62c9",
  opencode: "#57505f",
  copilot: "#a63d6f",
  gemini: "#0f7796",
};

/** Initials from a name: the first letters of its first two words. */
export function initialsOf(name: string): string {
  const words = name.split(/[^A-Za-z0-9]+/).filter((w) => w !== "");
  return (words.length > 1 ? `${words[0]!.slice(0, 1)}${words[1]!.slice(0, 1)}` : words.join("").slice(0, 2)).toUpperCase();
}

/** An agent's tile (docs/design/act5/SPEC.md §2): its white glyph at 64% on its colour, radius 30%
 * of the size; `other` is initials in `text-secondary` on `selection`. Decorative: the name is
 * always beside it. Sizes: 16 rest line, 18 header and panel, 22 usage card, 28 pages. */
function AgentAvatar(p: { agent: AgentKind; name: string; size: number }) {
  const radius = Math.round(p.size * 0.3);
  if (p.agent === "other") {
    return (
      <row w={p.size} h={p.size} center radius={radius} fill="selection" role="none">
        <text size={Math.round(p.size * 0.38)} weight={700} color="text-secondary" noWrap>{initialsOf(p.name)}</text>
      </row>
    );
  }
  return (
    <row w={p.size} h={p.size} center radius={radius} fill={hex(AGENT_HUES[p.agent])} role="none">
      <icon size={Math.round(p.size * 0.64)} color={hex("#ffffff")}>{`agent-${p.agent}` as const}</icon>
    </row>
  );
}

/** Decorative initials tinted for a manager, worker or neutral box; with `agent`, that agent's tile. */
export function Avatar(p: { avatar?: AvatarModel; initials?: string; size?: number; agent?: AgentKind; name?: string }) {
  const size = p.size ?? 26;
  if (p.agent !== undefined) return <AgentAvatar agent={p.agent} name={p.name ?? p.initials ?? ""} size={size} />;
  const initials = p.initials ?? p.avatar?.initials ?? "";
  const hue = p.avatar !== undefined ? HUES[p.avatar.hue] : undefined;
  const fill = hue !== undefined ? hex(p.avatar!.kind === "worker" ? hue.tint : hue.base) : undefined;
  return (
    <row w={size} h={size} center radius={Math.round(size * 0.3)} role="none" {...(fill !== undefined ? { fill } : { fill: "selection" as const })}>
      <text size={Math.round(size * 0.38)} weight={700} color={fill !== undefined ? hex("#ffffff") : "text-secondary"} noWrap>{initials}</text>
    </row>
  );
}
