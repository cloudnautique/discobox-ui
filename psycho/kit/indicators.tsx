import { hex } from "@rune/ui";
import type { Color, IconName } from "@rune/ui";
import type { BoxItem } from "../model";
import { CAPTION } from "./text";

const DISCO = [hex("#f45cff"), hex("#a77bff"), hex("#ffc95c")];

/** A count badge with a disco gradient, hidden at zero. */
export function Badge(p: { count: number }) {
  if (p.count <= 0) return <box />;
  return (
    <row h={18} minW={18} px={6} center radius={9} fill="badge-solid" gradient={DISCO} angle={135} shadow="badge-glow" role="none">
      <text size={11} weight={600} color={hex("#1d1424")} tabular noWrap>{String(p.count)}</text>
    </row>
  );
}

/** A filled or outlined status dot with an optional corner radius. */
export function Dot(p: { color?: Color; size?: number; radius?: number; ring?: boolean }) {
  const size = p.size ?? 8;
  const radius = p.radius ?? size / 2;
  const color = p.color ?? "text-tertiary";
  return p.ring === true
    ? <box w={size} h={size} radius={radius} border={color} borderWidth={1.5} />
    : <box w={size} h={size} radius={radius} fill={color} />;
}

/** A status light for attention, work in progress, running, or idle. */
export function Light(p: { state: "attention" | "working" | "done" | "idle"; animate?: boolean }) {
  if (p.state === "attention") return <statusLight light="attention" />;
  if (p.state === "working") return <statusLight light="on" working animate={p.animate !== false} />;
  if (p.state === "done") return <statusLight light="on" />;
  return <statusLight light="off" />;
}

/** The attention, working, or completed marker in an activity timeline. */
export function ActivityMarker({ state, animate }: { state: string; animate: boolean }) {
  if (state === "waiting") return <row w={22} h={22} center><Light state="attention" /></row>;
  if (state === "working") return <row w={22} h={22} center><Light state="working" animate={animate} /></row>;
  return (
    <row w={22} h={22} radius={11} center fill="selection">
      <text size={12} weight={700} color="success">✓</text>
    </row>
  );
}

/** Whether the box is waiting for a person or has failed. */
export function boxAttention(b: BoxItem): boolean {
  return b.light === "attention" || b.light === "error";
}

/** Whether the box is running. */
export function boxRunning(b: BoxItem): boolean {
  return b.lifecycle === "running";
}

/** A box's light in a list: working first, then whether it needs someone, then whether it runs. */
export function boxLight(b: BoxItem): "attention" | "working" | "done" | "idle" {
  if (b.working) return "working";
  return boxAttention(b) ? "attention" : boxRunning(b) ? "done" : "idle";
}

type PillProps =
  | { variant: "removable"; k: string; text: string; glyph?: IconName; onRemove: () => void }
  | { variant: "action"; k: string; text: string; hot?: boolean; disabled?: boolean; help?: string; onPress: () => void }
  | { variant: "compact" | "regular"; children: string; hot?: boolean }
  | { variant: "status"; text: string; color?: Color; help?: string }
  | { variant: "tag"; text: string }
  | { variant: "subtle"; text: string };

/** An action chip, status lozenge, or passive tag. */
export function Pill(p: PillProps) {
  if (p.variant === "removable") {
    return (
      <row key={p.k} h={20} maxW={200} pl={8} pr={3} gap={4} align="center" radius={10} fill="selection">
        {p.glyph !== undefined && <icon size={10} color="accent">{p.glyph}</icon>}
        <text size={11} weight={500} color="text" noWrap truncate minW={0}>{p.text}</text>
        <row key={`${p.k}-remove`} w={16} h={16} center radius={8} role="button" label={`Remove ${p.text}`}
          cursor="pointer" focusable hover="hover" onPress={p.onRemove}>
          <icon size={9} color="text-secondary">{"x" as const}</icon>
        </row>
      </row>
    );
  }
  if (p.variant === "action") {
    const hot = p.hot === true;
    const off = p.disabled === true;
    return (
      <row key={p.k} h={24} px={9} gap={6} align="center" radius={7} fill="selection" role="button" label={p.text}
        {...(p.help !== undefined ? { help: p.help } : {})}
        {...(off ? { disabled: true, opacity: 0.5 } : { cursor: "pointer" as const, focusable: true, hover: "hover" as const, onPress: p.onPress })}>
        {hot && <Dot color="activity-attention" size={6} />}
        <text size={12} weight={hot ? 600 : 500} color={hot ? "accent" : "text"} noWrap>{p.text}</text>
      </row>
    );
  }
  if (p.variant === "status") {
    return (
      <row h={18} px={7} gap={5} center radius={9} fill="canvas" border="border" borderWidth={1}
        {...(p.help !== undefined ? { help: p.help } : {})}>
        {p.color !== undefined && <Dot size={7} radius={4} color={p.color} />}
        <text size={10.5} color="text-secondary" noWrap>{p.text}</text>
      </row>
    );
  }
  if (p.variant === "tag") {
    return <row h={18} px={6} align="center" radius={4} border="border" borderWidth={1}><text {...CAPTION}>{p.text}</text></row>;
  }
  if (p.variant === "subtle") {
    return <row h={22} px={8} center radius={7} fill="selection"><text size={12} weight={500} color="text-secondary" noWrap>{p.text}</text></row>;
  }
  const hot = p.hot === true;
  const compact = p.variant === "compact";
  return (
    <row h={compact ? 18 : 20} px={compact ? 7 : 8} center radius={compact ? 9 : 10}
      fill={hot ? "selection" : "canvas"} border={hot ? "accent" : "border"} borderWidth={1}>
      <text size={compact ? 10.5 : 11} weight={hot ? 600 : 400} color={hot ? "accent" : "text-secondary"} noWrap>{p.children}</text>
    </row>
  );
}

/** A labelled status with an optional dot in the same color. */
export function StatusBadge(p: { text: string; color: Color; showDot?: boolean }) {
  return (
    <row gap={5} align="center" label={p.text}>
      {p.showDot === true && <Dot size={7} color={p.color} />}
      <text {...CAPTION} color={p.color}>{p.text}</text>
    </row>
  );
}
