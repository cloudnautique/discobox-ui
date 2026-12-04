// The onboarding prototype (demo only), from `PrototypeModel` (src/ui/psycho/prototype.rs).
// Rust lays the window out from three scripted views: `prototypeNav` (the sidebar, or a rail of
// icons on Boxes), `prototype` (the page) and `prototypeSheet` (inside the app's sheet overlay).
// The classic box list, terminals and files are Rust, placed beside or under these by
// `ui::prototype_live`. Design: docs/design/onboarding/README.md.
import type { PrototypeModel } from "../model";
import { C } from "./kit";
import { Rail, Sidebar } from "./shell";
import { Home, Setup } from "./setup";
import { Manager } from "./manager";
import { Credentials, Explainer, Inbox } from "./credentials";

export { prototypeSheet } from "./credentials";

export function prototype(_view: unknown, m: PrototypeModel) {
  const page = m.screen === "setup" ? <Setup m={m} />
    : m.screen === "manager" ? <Manager m={m} />
      : m.screen === "credentials" ? <Credentials m={m} />
        : m.screen === "explainer" ? <Explainer m={m} />
          : m.screen === "inbox" ? <Inbox m={m} />
            : <Home m={m} />;
  const live = m.screen === "manager" && (m.manager?.tab ?? 0) >= 3;
  // On a manager's Terminal and Files tabs the page is only its header; the live pane goes under.
  return <col key="prototype" w="full" {...(live ? {} : { h: "full" as const })} fill={C.window}>{page}</col>;
}

export function prototypeNav(_view: unknown, m: PrototypeModel) {
  return m.screen === "boxes" ? <Rail m={m} /> : <Sidebar m={m} />;
}
