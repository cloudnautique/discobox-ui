// The onboarding prototype (demo only): the whole window, from `PrototypeModel`
// (src/ui/psycho/prototype.rs). Sheets are drawn by `prototypeSheet` inside the app's own sheet
// overlay. Design: docs/design/onboarding/README.md.
import type { PrototypeModel } from "../model";
import { C, VLine } from "./kit";
import { Sidebar } from "./shell";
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
  return (
    <row key="prototype" w="full" h="full" fill={C.window}>
      {m.screen !== "setup" && <Sidebar m={m} />}
      {m.screen !== "setup" && <VLine />}
      {page}
    </row>
  );
}
