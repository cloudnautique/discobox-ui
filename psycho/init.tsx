// The entry the app starts from (src/ui/psycho/mod.rs). Each export is a view the app renders
// as `name(view, model)`; the app lists them in `VIEWS` and pins them whenever the script
// (re)starts. Models are generated from Rust into ./model.ts.
export { inspector } from "./inspector/view";
export { taskServices } from "./inspector/services";
export { usageShelf } from "./usage/shelf";
export { boxList } from "./boxes/list";
export { inbox } from "./boxes/inbox";
export { taskList } from "./tasks/list";
export { boxHeader, stoppedBar, workspaceHeader } from "./workspace/header";
export { managerPage } from "./manager/overview";
export { panel } from "./panel/panel";
export { settingsPage } from "./settings/pages";
export { commands } from "./commands/sheet";
export { poolResources } from "./pool/sheet";
export { settingsTabs } from "./settings/tabs";
export { settingsSheet } from "./settings/sheets";
export { harnessBody } from "./settings/harness";
export { newBox } from "./newbox/view";
export { shellSidebar } from "./shell/sidebar";
export { harnessesPage } from "./harnesses/harnesses";
export { identitiesPage } from "./identities/identities";
export { home } from "./shell/home";
export { onboardingHarness } from "./onboarding/harness";
export { onboardingAgent } from "./onboarding/agent";
export { signIn } from "./signin/view";
