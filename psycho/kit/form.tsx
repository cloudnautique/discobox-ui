// The pieces every Settings page is built from, as src/ui/settings.rs drew them: grouped
// sections of labelled rows on the window's surface.
import { sendSettings } from "../send";
import type { Child } from "@rune/ui";
import type { Pref } from "../model";
import type { IconName } from "@rune/ui";
import { Button } from "./buttons";
import { Caption, Label, MONO_CAPTION } from "./text";

/** One labelled row: the label on the left, its control on the right, a caption beneath. */
export function Line(p: { label: string; control: Child; caption?: string }) {
  return (
    <col px={12} py={9} gap={4}>
      <row w="full" gap={12} align="center">
        <text size={13} color="text" noWrap grow={1}>{p.label}</text>
        {p.control}
      </row>
      {p.caption !== undefined && <Caption fullWidth text={p.caption} />}
    </col>
  );
}

/** A preference switch with the standard settings toggle behavior. */
export function Switch(p: { name: string; pref: Pref; on: boolean; enabled?: boolean }) {
  return (
    <switch name={p.name} label={p.name} on={p.on} enabled={p.enabled ?? true}
      onToggle={() => sendSettings.page({ op: "setPref", pref: p.pref, on: !p.on })} />
  );
}

/** A scrolling group of form sections, optionally keyed as a nested settings form. */
export function Form({ children, named }: { children: Child[]; named?: boolean }) {
  return (
    <col {...(named === true ? { key: "settings-form" } : {})} w="full" grow={1} minH={0} scrollY>
      <col w="full" px={24} py={20} gap={18}>{children}</col>
    </col>
  );
}

/** A disclosure row with a chevron or a button that expands its content in place. */
export function Disclosure(p: { name: string; title: string; open: boolean; onPress: () => void; variant?: "button"; children?: Child }) {
  if (p.variant === "button") {
    return (
      <col gap={6}>
        <Button key={p.name} title={p.title} onPress={p.onPress} />
        {p.open && p.children}
      </col>
    );
  }
  const chevron: IconName = p.open ? "chevron-down" : "chevron-right";
  return (
    <semantics expanded={p.open}>
      <row key={p.name} w="full" px={12} py={9} gap={6} align="center" cursor="pointer" role="button" focusable
        label={p.title} onPress={p.onPress}>
        <icon size={12} color="text-secondary">{chevron}</icon>
        <text size={13} color="text">{p.title}</text>
      </row>
    </semantics>
  );
}

/** A labelled checkbox row with a switch indicator. */
export function Toggle(p: { name: string; title: string; on: boolean; disabled: boolean; onPress: () => void }) {
  return (
    <semantics checked={p.on}>
      <row gap={8} align="center" role="checkbox" label={p.title} focusable disabled={p.disabled} onPress={p.onPress}>
        <switch name={p.name} on={p.on} enabled={!p.disabled} label={p.title} focusable={false} />
        <Label variant="wrapped">{p.title}</Label>
      </row>
    </semantics>
  );
}

/** A radio selection indicator for a custom choice row. */
export function Radio({ on }: { on: boolean }) {
  return (
    <row w={16} h={16} radius={8} center border={on ? "accent" : "border"} borderWidth={1.5}>
      {on && <box w={8} h={8} radius={4} fill="accent" />}
    </row>
  );
}

/** Selectable monospaced content in a scrolling inset. */
export function Code({ text }: { text: string }) {
  return (
    <col w="full" maxH={150} scrollY fill="canvas" radius={5} pad={8}>
      <text {...MONO_CAPTION} wrap selectable>{text}</text>
    </col>
  );
}
