// The app's small controls and text styles, as src/ui/widgets.rs and theme::font draw them.
// Shared by every view.
import type { IconName, TextProps } from "@rune/ui";

export const CAPTION: TextProps = { size: 10.5, color: "text-secondary" };
export const CALLOUT: TextProps = { size: 12, color: "text" };
export const CALLOUT_SECONDARY: TextProps = { size: 12, color: "text-secondary" };
export const CALLOUT_MEDIUM: TextProps = { size: 12, weight: "medium", color: "text" };
export const HEADLINE: TextProps = { size: 13, weight: "semibold", color: "text" };

type Press = () => void;

/** `icon_button`: a 26 x 24 glyph with a tooltip. */
export function IconButton(p: { key: string; glyph: IconName; help: string; onPress: Press; disabled?: boolean }) {
  return (
    <row key={p.key} w={26} h={24} center radius={5} hover="hover" cursor="pointer" focusable role="button"
      label={p.help} help={p.help} disabled={p.disabled === true} onPress={p.onPress}>
      <icon size={15} color="text-secondary">{p.glyph}</icon>
    </row>
  );
}

/** `button` (not prominent): a bordered push button. */
export function Button(p: { key: string; title: string; onPress: Press; disabled?: boolean }) {
  return (
    <row key={p.key} h={24} px={10} align="center" radius={6} fill="surface" border="border" borderWidth={1}
      hover="hover" cursor="pointer" focusable role="button" label={p.title} disabled={p.disabled === true}
      onPress={p.onPress}>
      <text {...CALLOUT_MEDIUM} noWrap>{p.title}</text>
    </row>
  );
}

/** `menu_button`: a button with a chevron that opens a menu. */
export function MenuButton(p: { key: string; title: string; onPress: Press; disabled?: boolean }) {
  return (
    <row key={p.key} h={24} pl={9} pr={6} gap={6} align="center" radius={6} fill="surface" border="border"
      borderWidth={1} hover="hover" cursor="pointer" focusable role="button" label={p.title}
      disabled={p.disabled === true} menuTrigger onPress={p.onPress}>
      <text {...CALLOUT} noWrap>{p.title}</text>
      <icon size={11} color="text-secondary">{"chevron-down" as const}</icon>
    </row>
  );
}

/** `segmented`: one choice of a few, as a pill bar. */
export function Segmented<T extends string>(p: {
  key: string;
  options: readonly (readonly [T, string])[];
  selected: T;
  pick: (value: T) => void;
}) {
  return (
    <row key={p.key} grow={1} h={22} pad={2} gap={2} radius={6} fill="hover" role="tablist">
      {p.options.map(([value, title], i) => {
        const on = value === p.selected;
        return (
          <row key={`${p.key}-${i}`} grow={1} h="full" center radius={4} cursor="pointer" role="tab" focusable
            label={title} selected={on} fill={on ? "canvas" : undefined} shadow={on ? "segment" : undefined}
            hover={on ? undefined : "hover"} onPress={() => p.pick(value)}>
            <text size={10.5} weight={on ? "semibold" : "regular"} color={on ? "text" : "text-secondary"}>
              {title}
            </text>
          </row>
        );
      })}
    </row>
  );
}

export function Hairline() {
  return <box w="full" h={1} fill="border" />;
}
