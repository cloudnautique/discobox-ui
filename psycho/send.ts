// What the views ask the app to do: one typed sender per area, as `send.pool({ op: "close" })`.
// An area's actions are the Rust enum beside its model (`<Area>Action`); a new area adds its line
// here and to `Action` (or `SettingsAction`) in src/ui/psycho/action.rs. The two windows run the
// same scripts but take different actions, so each has its own senders.
import { dispatch } from "@app";
import type * as M from "./model";

/** The main window's. */
export const send = {
  activity: (action: M.ActivityAction) => dispatch({ type: "activity", action }),
  approvals: (action: M.ApprovalsAction) => dispatch({ type: "approvals", action }),
  asks: (action: M.AsksAction) => dispatch({ type: "asks", action }),
  boxes: (action: M.BoxesAction) => dispatch({ type: "boxes", action }),
  chat: (action: M.ChatAction) => dispatch({ type: "chat", action }),
  commands: (action: M.CommandsAction) => dispatch({ type: "commands", action }),
  github: (action: M.GithubAction) => dispatch({ type: "github", action }),
  harness: (action: M.HarnessAction) => dispatch({ type: "harness", action }),
  harnesses: (action: M.HarnessesAction) => dispatch({ type: "harnesses", action }),
  home: (action: M.HomeAction) => dispatch({ type: "home", action }),
  managers: (action: M.ManagersAction) => dispatch({ type: "managers", action }),
  newBox: (action: M.NewBoxAction) => dispatch({ type: "newBox", action }),
  onboarding: (action: M.OnboardingAction) => dispatch({ type: "onboarding", action }),
  pane: (action: M.PaneAction) => dispatch({ type: "pane", action }),
  panel: (action: M.PanelAction) => dispatch({ type: "panel", action }),
  pool: (action: M.PoolAction) => dispatch({ type: "pool", action }),
  rail: (action: M.RailAction) => dispatch({ type: "rail", action }),
  services: (action: M.ServicesAction) => dispatch({ type: "services", action }),
  shell: (action: M.ShellAction) => dispatch({ type: "shell", action }),
  statusBar: (action: M.StatusBarAction) => dispatch({ type: "statusBar", action }),
  taskboard: (action: M.TaskboardAction) => dispatch({ type: "taskboard", action }),
  tasks: (action: M.TasksAction) => dispatch({ type: "tasks", action }),
  work: (action: M.WorkAction) => dispatch({ type: "work", action }),
  workspace: (action: M.WorkspaceAction) => dispatch({ type: "workspace", action }),
};

/** The Settings and harness windows'. */
export const sendSettings = {
  catalog: (action: M.CatalogAction) => dispatch({ type: "catalog", action }),
  connections: (action: M.ConnectionsAction) => dispatch({ type: "connections", action }),
  harnessWindow: (action: M.HarnessWindowAction) => dispatch({ type: "harnessWindow", action }),
  identity: (action: M.IdentityAction) => dispatch({ type: "identity", action }),
  keybindings: (action: M.KeybindingsAction) => dispatch({ type: "keybindings", action }),
  page: (action: M.PageAction) => dispatch({ type: "page", action }),
};
