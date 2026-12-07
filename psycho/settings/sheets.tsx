// The words of the Settings window's sheets. Their frames and default buttons stay Rust
// (src/ui/settings.rs), so nothing irreversible runs from here.
import type { SettingsSheet } from "../model";
import { HEADLINE } from "../widgets";
import { Caption } from "./form";

export function settingsSheet(_view: unknown, m: SettingsSheet) {
  switch (m.sheet) {
    case "remove":
      return (
        <col w="full" gap={10}>
          <text {...HEADLINE}>Remove saved computer?</text>
          <Caption
            text={`Remove ${m.name}? This removes the saved address. Access and any active connection remain available.`} />
        </col>
      );
  }
}
