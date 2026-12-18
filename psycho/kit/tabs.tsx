import type { IconName } from "@rune/ui";

export type TabItem<T extends string> = { id: T; title: string; icon: IconName };

/** A segmented bar of panes: an icon and a title each, the chosen one raised. Tabs are keyed
 * `<k>-<title>`. */
/** `compact` draws the icon on the selected tab only, for a bar of many tabs in a narrow place. */
export function TabBar<T extends string>(p: { k: string; label: string; tabs: TabItem<T>[]; on: T; onPick: (id: T) => void; compact?: boolean }) {
  return (
    <row gap={2} pad={3} radius={9} fill="selection" role="tablist" label={p.label}>
      {p.tabs.map((t) => {
        const on = t.id === p.on;
        return (
          <row key={`${p.k}-${t.title}`} h={26} px={8} gap={5} center radius={7} {...(on ? { fill: "surface" as const, shadow: "control" as const } : {})}
            role="tab" label={t.title} selected={on} cursor="pointer" focusable hover={on ? "surface" : "hover"}
            {...(on ? {} : { onPress: () => p.onPick(t.id) })}>
            {(on || !p.compact) && <icon size={14} color={on ? "text" : "text-secondary"}>{t.icon}</icon>}
            <text size={12.5} weight={500} color={on ? "text" : "text-secondary"} noWrap>{t.title}</text>
          </row>
        );
      })}
    </row>
  );
}
