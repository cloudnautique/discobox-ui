// The onboarding prototype (demo only), from `PrototypeModel` (src/ui/psycho/prototype.rs).
// Rust lays the window out from three scripted views: `prototypeNav` (the sidebar), `prototype`
// (the page) and `prototypeSheet` (inside the app's sheet overlay). Terminals, files and the
// inspector are the classic app's, placed under the page by `ui::prototype_live`. Design: docs/design/onboarding/README.md.
import type { PrototypeModel } from "../model";
import { C } from "./kit";
import { Sidebar } from "./shell";
import { BoxPage } from "./boxes";
import { Home, Setup } from "./setup";
import { Manager } from "./manager";
import { Credentials, Explainer, Inbox } from "./credentials";
import { Harness } from "./harness";
import { AgentSetup } from "./agent";

export { prototypeSheet } from "./credentials";

export function prototype(_view: unknown, m: PrototypeModel) {
  const page = m.screen === "setup" ? <Setup m={m} />
    : m.screen === "manager" ? <Manager m={m} />
      : m.screen === "credentials" ? <Credentials m={m} />
        : m.screen === "explainer" ? <Explainer m={m} />
          : m.screen === "inbox" ? <Inbox m={m} />
            : m.screen === "boxes" ? <BoxPage m={m} />
              : m.screen === "harness" ? <Harness m={m} />
                : m.screen === "agent" ? <AgentSetup m={m} />
                  : <Home m={m} />;
  const live = m.screen === "boxes" || (m.screen === "manager" && (m.manager?.tab ?? 0) >= 3);
  // In Boxes, and on a manager's Terminal and Files tabs, the page is only a header; Rust puts
  // the live terminal, files and inspector under it.
  return <col key="prototype" w="full" {...(live ? {} : { h: "full" as const })} fill={C.window}>{page}</col>;
}

export function prototypeNav(_view: unknown, m: PrototypeModel) {
  return <Sidebar m={m} />;
}
