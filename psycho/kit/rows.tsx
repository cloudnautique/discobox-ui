import type { Child, IconName, UiEvent } from "@rune/ui";
import { Badge, Dot, Light, Pill } from "./indicators";
import { Note } from "./notes";
import { CALLOUT_SEMIBOLD, CAPTION, Label, MONO_CAPTION, T } from "./text";

/** A full-width, indented, or pinned divider. */
export function Hairline({ variant = "full", indent = 38 }: { variant?: "full" | "indented" | "bottom"; indent?: number }) {
  if (variant === "bottom") return <box pin={{ left: 0, right: 0, bottom: 0 }} h={1} fill="border" />;
  if (variant === "indented") return <box h={1} fill="border" ml={indent} />;
  return <box w="full" h={1} fill="border" />;
}

/** A shell navigation row with an icon, label, and optional note. */
export function NavRow(p: { k: string; icon: "home" | "inbox" | "sparkles" | "gear" | "key" | "tasks"; label: string; selected?: boolean; note?: string; hot?: boolean; badge?: number; onPress: () => void }) {
  const on = p.selected === true;
  const count = p.badge ?? 0;
  const said = p.note ?? (count > 0 ? String(count) : undefined);
  return (
    <row key={p.k} h={30} px={8} gap={10} align="center" radius={8} {...(on ? { fill: "selection" as const } : {})}
      role="button" label={said !== undefined ? `${p.label}: ${said}` : p.label} selected={on} cursor="pointer" focusable
      hover={on ? "selection" : "hover"} onPress={p.onPress}>
      <icon size={16} color="text-secondary">{p.icon}</icon>
      <text size={13} weight={500} color="text" grow={1} noWrap>{p.label}</text>
      {p.note !== undefined && <text size={11.5} weight={p.hot === true ? 600 : 400} color={p.hot === true ? "accent" : "text-tertiary"} noWrap>{p.note}</text>}
      {count > 0 && <Badge count={count} />}
    </row>
  );
}

/** The header of a section of a list: its title, then what sits at the right (`children`). With
 * `fold` the title is a button that opens and shuts the section, with a dot when `needs`. */
export function SectionHeader(p: { title: string; fold?: { k: string; label: string; open: boolean; needs?: boolean; onPress: () => void }; children?: Child }) {
  const f = p.fold;
  return (
    <row w="full" px={8} pt={10} pb={2} gap={6} align="center">
      {f === undefined
        ? <row grow={1}><Label>{p.title}</Label></row>
        : (
          <row key={f.k} gap={6} align="center" grow={1} role="button" label={f.label} cursor="pointer" focusable onPress={f.onPress}>
            <icon size={10} color="text-tertiary">{f.open ? ("chevron-down" as const) : ("chevron-right" as const)}</icon>
            <Label>{p.title}</Label>
            {f.needs === true && <Dot color="accent" size={6} />}
          </row>
        )}
      {p.children}
    </row>
  );
}

/** The header of a group of rows: its icon, its name (a repository's owner lighter) and its count.
 * With `onPress` it folds the group; without, the group is open and the header only names it. */
export function GroupRow(p: { k: string; glyph: IconName; owner: string; name: string; count: number; open: boolean; needs: boolean; onPress?: () => void }) {
  const folded = !p.open;
  const label = `${p.owner}${p.name}, ${p.count} ${p.count === 1 ? "task" : "tasks"}${folded && p.needs ? ", needs you" : ""}`;
  return (
    <semantics expanded={p.open}>
      <row key={p.k} w="full" h={26} px={8} gap={6} align="center" radius={8} label={label}
        {...(p.onPress !== undefined ? { role: "button" as const, cursor: "pointer" as const, focusable: true, hover: "hover" as const, onPress: p.onPress } : { role: "heading" as const })}>
        {p.onPress !== undefined && <icon size={10} color="text-tertiary">{p.open ? ("chevron-down" as const) : ("chevron-right" as const)}</icon>}
        <icon size={12} color="text-secondary">{p.glyph}</icon>
        <rich {...T.caption} noWrap truncate grow={1} minW={0}>{[p.owner, { text: p.name, weight: 600, color: "text" }]}</rich>
        {folded && p.needs && <Dot color="accent" size={6} />}
        <text {...T.caption} color="text-tertiary" noWrap>{p.count}</text>
      </row>
    </semantics>
  );
}

type SelectableRowProps = {
  key: string;
  label: string;
  onPress: (event: UiEvent) => void;
  children?: Child;
} & (
  | { variant: "connection"; selected: boolean }
  | { variant: "sidebar"; selected: boolean; depth: number; manager: boolean; reachable: boolean }
  | { variant: "page"; reachable: boolean }
  | { variant: "card"; selected: boolean }
);

/** A list row: a selectable connection or sidebar tree option, or one on a page that opens. */
export function SelectableRow(p: SelectableRowProps) {
  if (p.variant === "page") {
    return (
      <row key={p.key} w="full" px={10} py={8} gap={10} align="center" radius={8} opacity={p.reachable ? 1 : 0.6}
        role="button" label={p.label} cursor="pointer" focusable hover="hover" onPress={p.onPress}>{p.children}</row>
    );
  }
  const hover = p.selected ? "selection" : "hover";
  if (p.variant === "card") {
    // One of a list of cards (the Needs you page's): the selected one is tinted.
    return (
      <semantics role="option" checked={p.selected}>
        <row key={p.key} w="full" px={16} py={12} gap={12} align="center" fill={p.selected ? "selection" : "surface"}
          label={p.label} cursor="pointer" focusable hover={hover} onPress={p.onPress}>{p.children}</row>
      </semantics>
    );
  }
  return (
    <semantics role="option" checked={p.selected}>
      {p.variant === "connection"
        ? <row key={p.key} w="full" px={12} py={9} gap={12} align="center" cursor="pointer"
            label={p.label} fill={p.selected ? "selection" : undefined} hover={hover} onPress={p.onPress}>{p.children}</row>
        : <row key={p.key} w="full" pl={8 + p.depth * 14} pr={8} py={p.manager ? 5 : 6} gap={p.manager ? 10 : 9}
            align="center" radius={8} opacity={p.reachable ? 1 : 0.6} {...(p.selected ? { fill: "selection" as const } : {})}
            label={p.label} cursor="pointer" focusable hover={hover} onPress={p.onPress}>{p.children}</row>}
    </semantics>
  );
}

/** A label and value in a stacked detail list or on a single fact row. */
export function Fact(p: { label: string; value: string; variant: "row" | "stacked"; key?: string }) {
  if (p.variant === "stacked") {
    return (
      <col gap={2}>
        <text size={10.5} color="text-tertiary">{p.label}</text>
        <text size={12} color="text" maxLines={2}>{p.value}</text>
      </col>
    );
  }
  return (
    <row key={p.key} w="full" gap={8} align="start">
      <text {...T.caption} color="text-secondary" w={90}>{p.label}</text>
      <text size={12} color="text" grow={1} minW={0} wrap>{p.value}</text>
    </row>
  );
}

/** A progress entry with a leading marker and optional secondary text. */
export function ProgressRow({ label, value, state }: { label: string; value: string; state: string }) {
  return (
    <row key={`onboarding-sofar-${label}`} w="full" gap={8} align="start">
      <box h={16} center>{state === "done" ? <Dot color="text" size={7} /> : state === "waiting" ? <Dot color="accent" size={7} /> : <Dot ring size={7} />}</box>
      <col grow={1} minW={0} gap={1}>
        <text size={12} color={state === "todo" ? "text-tertiary" : "text"} wrap>{label}</text>
        {value !== "" && <text {...T.caption} color={state === "waiting" ? "accent" : "text-secondary"} wrap>{value}</text>}
      </col>
    </row>
  );
}

type HeaderProps =
  | { variant: "session"; title: string; subtitle: string; children?: Child }
  | { variant: "greeting"; title: string; date: string; children?: Child };

/** A session toolbar or a greeting with a date and supporting content. */
export function Header(p: HeaderProps) {
  if (p.variant === "greeting") {
    return (
      <col key="home-header" w="full" gap={6}>
        <text size={13} weight={600} color="text-secondary">{p.date}</text>
        <text size={30} weight={650} tracking={-0.75} color="text" role="heading" label={p.title}>{p.title}</text>
        {p.children}
      </col>
    );
  }
  return (
    <col w="full">
      <row w="full" h={52} px={18} gap={12} align="center">
        <col grow={1} minW={0} gap={0}>
          <text size={13} weight={600} color="text" noWrap truncate>{p.title}</text>
          <text {...T.caption} noWrap truncate>{p.subtitle}</text>
        </col>
        {p.children}
      </row>
      <Hairline />
    </col>
  );
}

/** A first-run step with a numbered marker, description, and optional action. */
export function FirstRunStep(p: { number: string; title: string; body: string; done?: boolean; on: boolean; action?: Child }) {
  const done = p.done === true;
  return (
    <row w="full" gap={14} align="start" opacity={p.on || done ? 1 : 0.55}>
      <row w={26} h={26} radius={13} center fill={done ? "text" : p.on ? "accent" : "canvas"} border={done ? "text" : p.on ? "accent" : "border"} borderWidth={1}>
        <text size={11} weight={700} color={done || p.on ? "on-accent" : "text-secondary"}>{done ? "✓" : p.number}</text>
      </row>
      <col grow={1} minW={0} gap={4}>
        <text size={13} weight={600} color="text">{p.title}</text>
        <Note variant="paragraph">{p.body}</Note>
        {p.action}
      </col>
    </row>
  );
}

/** A numbered setup step with dimmed future steps and content on the current step. */
export function SetupStep(p: { number: number; current: number; title: string; children?: Child }) {
  const state = p.number < p.current ? "done" : p.number === p.current ? "now" : "next";
  return (
    <row w="full" gap={10} align="start" opacity={state === "next" ? 0.5 : 1}>
      <row w={20} h={20} radius={10} center fill={state === "done" ? "text" : "canvas"} border={state === "now" ? "accent" : "border"} borderWidth={1}>
        <text size={10.5} weight={700} color={state === "done" ? "canvas" : "text"}>{state === "done" ? "✓" : String(p.number)}</text>
      </row>
      <col grow={1} minW={0} gap={6}>
        <text {...CALLOUT_SEMIBOLD}>{p.title}</text>
        {state === "now" && p.children}
      </col>
    </row>
  );
}

/** A harness check result at shelf or onboarding density. */
export function CheckRow({ key, state, title, result, animate, density }: {
  key: string;
  state: string;
  title: string;
  result?: string;
  animate: boolean;
  density: "compact" | "comfortable";
}) {
  const compact = density === "compact";
  const size = compact ? 14 : 16;
  const glyphSize = compact ? 8 : 9;
  return (
    <row key={key} w="full" h={compact ? 24 : 28} gap={10} align="center">
      <row w={18} center>
        {state === "done" ? <row w={size} h={size} radius={size / 2} center fill="text"><text size={glyphSize} weight={700} color="canvas">✓</text></row>
          : state === "failed" ? <row w={size} h={size} radius={size / 2} center fill="accent"><text size={glyphSize} weight={700} color="on-accent">!</text></row>
          : state === "now" ? <Light state="working" animate={animate} />
          : <Dot ring size={compact ? 9 : 10} />}
      </row>
      <text size={12} color={state === "next" ? "text-tertiary" : "text"} grow={1} minW={0} noWrap truncate>{title}</text>
      {result !== undefined && <text size={11} mono color="text-secondary" noWrap truncate>{result}</text>}
    </row>
  );
}

type UsageMeterProps =
  | { variant: "shelf"; title: string; used: number; rest: number; warning: boolean; percent: string }
  | { variant: "limits"; used: number; hot: boolean };

/** A compact labelled quota meter or a wider bar for a usage limit. */
export function UsageMeter(p: UsageMeterProps) {
  if (p.variant === "shelf") {
    return (
      <row gap={8} align="center">
        <text {...CAPTION} w={44} truncate>{p.title}</text>
        <row grow={1} minW={36} h={4} radius={2} fill="border">
          <box grow={p.used} h="full" radius={2} fill={p.warning ? "warning" : "accent"} />
          <box grow={p.rest} />
        </row>
        <text {...MONO_CAPTION} w={38}>{p.percent}</text>
      </row>
    );
  }
  const used = Math.min(Math.max(p.used, 0), 1);
  return (
    <row grow={1} minW={40} h={8} radius={4} fill="hover">
      <box grow={Math.max(used, 0.02)} h={8} radius={4} fill={p.hot ? "accent" : "text-secondary"} />
      <box grow={Math.max(1 - used, 0.0001)} h={8} />
    </row>
  );
}

/** A list item: its title, then a caption with its status beside it, and its actions on the right.
 * Title and caption truncate, so a long name or many buttons never overlap them. With `stack`
 * (for actions too wide to leave the caption room) the actions go under the caption, right-aligned. */
export function ItemRow(p: { title: string; caption: string; status: string; ok: boolean; actions: Child[]; stack?: boolean }) {
  const text = (
    <col grow={1} minW={0} gap={3}>
      <text {...CALLOUT_SEMIBOLD} noWrap truncate>{p.title}</text>
      <row w="full" gap={8} align="center">
        <Pill variant="status" text={p.status} color={p.ok ? "success" : "accent"} />
        <text {...CAPTION} noWrap truncate minW={0}>{p.caption}</text>
      </row>
    </col>
  );
  if (p.stack === true) {
    return (
      <col w="full" gap={8}>
        {text}
        <row w="full" gap={6} align="center"><box grow={1} />{p.actions}</row>
      </col>
    );
  }
  return (
    <row w="full" gap={10} align="center">
      {text}
      <row gap={6} align="center">{p.actions}</row>
    </row>
  );
}

/** A task on a page (Act 6, board 32), 42 high: its light, its name, what it is doing (in 500
 *  weight when it wants something of you), its agent, a time and a chevron. `depth` indents a task
 *  another task started below its parent. The whole row is one button. */
export function TaskRow(p: {
  k: string; label: string; light: Child; name: string; doing: string; strong: boolean; agent: Child; when: string;
  depth: number; reachable: boolean; onPress: () => void;
}) {
  return (
    <row key={p.k} w="full" h={42} pl={14} pr={12} gap={12} align="center" opacity={p.reachable ? 1 : 0.6}
      role="button" label={p.label} cursor="pointer" focusable hover="hover" onPress={p.onPress}>
      <row w={1} grow={2} minW={0} gap={12} align="center">
        {p.depth > 0 && <box w={p.depth * 18 - 12} />}
        <row w={12} center>{p.light}</row>
        <text size={13} weight={500} color="text" noWrap truncate grow={1} minW={0}>{p.name}</text>
      </row>
      <text size={12.5} weight={p.strong ? 500 : 400} color={p.strong ? "text" : "text-secondary"} noWrap truncate w={1} grow={3} minW={0}>{p.doing}</text>
      {p.agent}
      <text {...T.caption} tabular noWrap w={56} textAlign="end">{p.when}</text>
      <icon size={11} color="text-tertiary">{"chevron-right" as const}</icon>
    </row>
  );
}
