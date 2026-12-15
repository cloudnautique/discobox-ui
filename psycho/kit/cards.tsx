import type { Child, Props } from "@rune/ui";
import { CALLOUT_SEMIBOLD, Label, T } from "./text";

type CardProps = { key?: string; children?: Child } & (
  | { variant: "raised"; attention?: boolean; pad?: number; gap?: number; grow?: boolean }
  | { variant: "outlined"; accent?: boolean; pad?: number; gap?: number }
  | { variant: "harness"; selected: boolean }
  | { variant: "quota" }
  | { variant: "action"; label: string; disabled: boolean; onPress: () => void }
  | { variant: "callout" }
  | { variant: "inset"; title: string }
);

/** A content surface with density, emphasis, and interaction determined by its variant. */
export function Card(p: CardProps) {
  let look: Props;
  switch (p.variant) {
    case "raised":
      look = {
        w: "full", ...(p.grow === true ? { grow: 1 } : {}), pad: p.pad ?? 16, gap: p.gap ?? 8,
        radius: 14, fill: "surface", shadow: "card",
        ...(p.attention === true ? { border: "activity-attention" as const, borderWidth: 1.5 } : {}),
      };
      break;
    case "outlined":
      look = { w: "full", pad: p.pad ?? 14, gap: p.gap ?? 6, radius: 10, fill: "surface", border: p.accent === true ? "accent" : "border", borderWidth: 1 };
      break;
    case "harness":
      look = { w: 1, grow: 1, h: 104, px: 16, py: 14, gap: 12, radius: 10, fill: "surface", border: p.selected ? "accent" : "border", borderWidth: 1 };
      break;
    case "quota":
      look = { w: "full", gap: 7, pad: 8, radius: 6, fill: "surface" };
      break;
    case "action":
      look = {
        w: "full", pad: 10, gap: 4, radius: 6, fill: "chrome", hover: "hover",
        label: p.label, role: "button", focusable: !p.disabled, disabled: p.disabled, onPress: p.onPress,
      };
      break;
    case "callout":
      look = { w: "full", pad: 14, gap: 8, radius: 10, fill: "selection", border: "accent", borderWidth: 1 };
      break;
    case "inset":
      look = { w: "full", gap: 8, pad: 12, radius: 6, fill: "chrome", border: "border", borderWidth: 1 };
      break;
  }
  return (
    <col {...(p.key !== undefined ? { key: p.key } : {})} {...look}>
      {p.variant === "inset" && <Label variant="wrapped">{p.title}</Label>}
      {p.children}
    </col>
  );
}

type SectionProps =
  | { variant: "grouped"; title?: string; rows: Child[] }
  | { variant: "panel"; title: string; count?: string; action?: Child; children?: Child }
  | { variant: "step"; number: string; title: string; done: boolean; children?: Child };

/** A group of settings rows, a labelled panel, or a numbered step. */
export function Section(p: SectionProps) {
  if (p.variant === "panel") {
    return (
      <col w="full" gap={6}>
        <row w="full" gap={6} align="center">
          <Label>{p.title}</Label>
          {p.count !== undefined && <text {...T.caption}>{p.count}</text>}
          <box grow={1} />
          {p.action}
        </row>
        {p.children}
      </col>
    );
  }
  if (p.variant === "step") {
    return (
      <row w="full" gap={14} align="start">
        <row w={24} h={24} radius={12} center fill={p.done ? "text" : "canvas"} border={p.done ? "text" : "border"} borderWidth={1}>
          <text size={11} weight={700} color={p.done ? "canvas" : "text-secondary"}>{p.done ? "✓" : p.number}</text>
        </row>
        <col gap={10} grow={1} minW={0}>
          <text size={15} weight={600} color="text">{p.title}</text>
          {p.children}
        </col>
      </row>
    );
  }
  const card: Child[] = [];
  p.rows.forEach((r, i) => {
    if (i > 0) {
      card.push(
        <row w="full" pl={12}>
          <box grow={1} h={1} fill="border" />
        </row>,
      );
    }
    card.push(r);
  });
  return (
    <col w="full" gap={6}>
      {p.title !== undefined && <text {...CALLOUT_SEMIBOLD} color="text-secondary" pl={4}>{p.title}</text>}
      <col w="full" radius={8} fill="canvas" border="border" borderWidth={1}>{card}</col>
    </col>
  );
}

/** The bar above the sidebar's Setup while boxes are picked: the title with `aside` beside it,
 *  the controls (`children`) under them, and a hint. Its key carries what
 *  it was drawn for (`bind`, `ui::bound::suffix`), so a press begun on a bar for other boxes is dropped. */
export function SelectionBar(p: { k: string; bind: string; title: string; aside: Child; hint: string; children?: Child }) {
  return (
    <col key={`${p.k}${p.bind}`} w="full" pad={10} gap={8} radius={10} fill="surface" shadow="card" role="group" label={p.title}>
      <row w="full" gap={8} align="center">
        <text size={12.5} weight={600} color="text" noWrap grow={1}>{p.title}</text>
        {p.aside}
      </row>
      <row w="full" gap={6} align="center">{p.children}</row>
      <text {...T.caption} wrap>{p.hint}</text>
    </col>
  );
}
