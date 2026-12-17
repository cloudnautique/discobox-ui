// The Settings window's toolbar of tabs, as a macOS Settings window draws its TabView. The
// window drag and the bar's key are Rust's (src/ui/settings.rs).
import { sendSettings } from "../send";
import type { IconName } from "@rune/ui";
import type { SettingsTab, SettingsTabsModel } from "../model";
import { CAPTION } from "../kit/text";

const ICONS: Record<SettingsTab, IconName> = {
  appearance: "palette",
  notifications: "bell",
  connections: "network",
  diagnostics: "activity",
  keybindings: "keyboard",
  harnesses: "terminal",
  credentials: "key",
};

export function settingsTabs(_view: unknown, m: SettingsTabsModel) {
  return (
    <row w="full" h={58} gap={2} center fill="chrome" role="tablist">
      <box pin={{ left: 0, right: 0, bottom: 0 }} h={1} fill="border" />
      {m.tabs.map((t) => (
        <semantics checked={t.selected}>
          <col key={`tab-${t.title.toLowerCase()}`} w={76} h={48} gap={3} center radius={6} cursor="pointer" role="tab"
            focusable label={t.title} fill={t.selected ? "hover" : undefined} hover="hover"
            onPress={() => sendSettings.page({ op: "tab", tab: t.tab })}>
            <icon size={18} color={t.selected ? "accent" : "text-secondary"}>{ICONS[t.tab]}</icon>
            <text {...CAPTION} color={t.selected ? "text" : "text-secondary"}>{t.title}</text>
          </col>
        </semantics>
      ))}
    </row>
  );
}
