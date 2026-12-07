// The pieces every Settings page is built from, as src/ui/settings.rs drew them: grouped
// sections of labelled rows on the window's surface.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { Pref } from "../model";
import { CALLOUT_SEMIBOLD, CAPTION } from "../widgets";

/** A titled card of rows, as `.formStyle(.grouped)` draws a Section. */
export function Section(p: { title?: string; rows: Child[] }) {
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

export function Caption({ text }: { text: string }) {
  return <text {...CAPTION} wrap w="full">{text}</text>;
}

/** One labelled row: the label on the left, its control on the right, a caption beneath. */
export function Line(p: { label: string; control: Child; caption?: string }) {
  return (
    <col px={12} py={9} gap={4}>
      <row w="full" gap={12} align="center">
        <text size={13} color="text" noWrap grow={1}>{p.label}</text>
        {p.control}
      </row>
      {p.caption !== undefined && <Caption text={p.caption} />}
    </col>
  );
}

/** A row that is only words. */
export function Note({ text }: { text: string }) {
  return (
    <col px={12} py={9}>
      <Caption text={text} />
    </col>
  );
}

export function Switch(p: { name: string; pref: Pref; on: boolean; enabled?: boolean }) {
  return (
    <switch name={p.name} label={p.name} on={p.on} enabled={p.enabled ?? true}
      onToggle={() => dispatch({ type: "setPref", pref: p.pref, on: !p.on })} />
  );
}

/** A grouped form: sections on the surface, scrolling as one. `named` keys it `settings-form`,
 * for a form below the page's root (the root's key is the app's). */
export function Form({ children, named }: { children: Child[]; named?: boolean }) {
  return (
    <box {...(named === true ? { key: "settings-form" } : {})} w="full" grow={1} minH={0} scrollY>
      <col w="full" px={24} py={20} gap={18}>{children}</col>
    </box>
  );
}
