// The entry the app starts from (src/ui/psycho/mod.rs). Each export is a view the app renders
// as `name(view, model)`; the app lists them in `VIEWS` and pins them whenever the script
// (re)starts. Models are generated from Rust into ./model/.
export { boxHeader } from "./workspace/header";
export { managerPage } from "./manager/reports";
export { paneActivity, workerActivity } from "./worker/activity";
export { panel } from "./panel/panel";
export { servicesRail } from "./inspector/rail";
export { settingsPage } from "./settings/pages";
export { commands } from "./commands/sheet";
export { poolResources } from "./pool/sheet";
export { settingsTabs } from "./settings/tabs";
export { settingsSheet } from "./settings/sheets";
export { harnessBody } from "./settings/harness";
export { newBox } from "./newbox/view";
export { shellSidebar } from "./shell/sidebar";
export { statusBar } from "./shell/statusbar";
export { harnessesPage } from "./harnesses/harnesses";
export { home } from "./shell/home";
export { onboardingHarness } from "./onboarding/harness";
export { onboardingAgent } from "./onboarding/agent";
export { signIn } from "./signin/view";
export { workInbox } from "./work/inbox";
export { taskHeader, taskList } from "./work/rail";
export { taskServices } from "./inspector/services";
// Act 6's lanes, empty until each fills its own.
export { chat } from "./chat/view";
export { chatComposer } from "./chat/composer";
export { managerPane } from "./manager/pane";
export { asksPage } from "./asks/page";
export { taskboard } from "./taskboard/view";
