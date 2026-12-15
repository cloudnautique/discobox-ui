// The app's small controls and text styles, as src/ui/widgets.rs and theme::font draw them.
// Shared by every view.
import type { IconName } from "@rune/ui";

import { CALLOUT, CALLOUT_MEDIUM } from "./kit/text";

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

type ButtonProps = {
  key: string;
  title: string;
  onPress: Press;
  disabled?: boolean;
  /** Filled with the accent colour, without a border. */
  prominent?: boolean;
  help?: string;
  opacity?: number;
};

/** `button`: a bordered push button, or a filled one when prominent. */
export function Button(p: ButtonProps) {
  const extra = { ...(p.help !== undefined && { help: p.help }), ...(p.opacity !== undefined && { opacity: p.opacity }) };
  if (p.prominent === true) {
    return (
      <row key={p.key} h={24} px={10} align="center" radius={6} fill="accent" hover="accent-hover" cursor="pointer"
        focusable role="button" label={p.title} disabled={p.disabled === true} onPress={p.onPress} {...extra}>
        <text {...CALLOUT_MEDIUM} color="on-accent" noWrap>{p.title}</text>
      </row>
    );
  }
  return (
    <row key={p.key} h={24} px={10} align="center" radius={6} fill="surface" border="border" borderWidth={1}
      hover="hover" cursor="pointer" focusable role="button" label={p.title} disabled={p.disabled === true}
      onPress={p.onPress} {...extra}>
      <text {...CALLOUT_MEDIUM} noWrap>{p.title}</text>
    </row>
  );
}

/** `menu_button`: a button with a chevron that opens a menu. */
export function MenuButton(p: { key: string; title: string; onPress: Press; disabled?: boolean; opacity?: number }) {
  return (
    <row key={p.key} h={24} pl={9} pr={6} gap={6} align="center" radius={6} fill="surface" border="border"
      borderWidth={1} hover="hover" cursor="pointer" focusable role="button" label={p.title}
      disabled={p.disabled === true} onPress={p.onPress} {...(p.opacity !== undefined && { opacity: p.opacity })}>
      <text {...CALLOUT} noWrap>{p.title}</text>
      <icon size={11} color="text-secondary">{"chevron-down" as const}</icon>
    </row>
  );
}

export function Hairline() {
  return <box w="full" h={1} fill="border" />;
}
