// The Settings window's Appearance, Notifications and Diagnostics pages, from the `settings`
// area (src/ui/psycho/settings.rs). Every change goes through `setPref` and friends, which Rust
// re-checks and saves; copy is verbatim from discobox-ui (UX-SPEC §4).
import { sendSettings } from "../send";
import type { Child } from "@rune/ui";
import type { SettingsModel, Theme } from "../model";
import { Form, Line, Switch } from "../kit/form";
import { catalog } from "./catalog";
import { connections } from "./connections";
import { keybindings } from "./keybindings";
import { CAPTION } from "../kit/text";
import { Button } from "../kit/buttons";
import { Section } from "../kit/cards";
import { Note } from "../kit/notes";

const THEMES: Theme[] = ["system", "light", "dark"];
const THEME_TITLES = ["System", "Light", "Dark"];

function appearance(m: SettingsModel): Child[] {
  const computer = m.mac ? "your Mac’s" : "your computer’s";
  return [
    <Section variant="grouped" title="Appearance" rows={[
      <Line label="Theme"
        control={<segmented name="appearance-theme" options={THEME_TITLES} selected={THEMES.indexOf(m.theme)} w={220}
          onPick={(e) => sendSettings.page({ op: "setTheme", theme: THEMES[e.index]! })} />}
        caption={`System follows ${computer} appearance. Applies to app windows and dialogs; terminal palettes stay independent.`} />,
    ]} />,
    <Section variant="grouped" title="Terminals" rows={[
      <Line label="Confirm before closing a shell"
        control={<Switch name="confirm-shell-close" pref="confirmShellClose" on={m.confirmShellClose} />}
        caption="Closing a shell ends its running process. Additional agent terminals always require confirmation." />,
    ]} />,
    <Section variant="grouped" title="Inspector" rows={[
      <Line label="When inspector is collapsed"
        control={<Button variant="menu" key="inspector-collapsed" title={m.compactRail ? "Show compact rail" : "Hide completely"}
          onPress={() => sendSettings.page({ op: "compactRailMenu" })} />}
        caption="The compact rail keeps the selected task’s services one click away. Change Toggle Inspector in Keybindings to customize its shortcut." />,
    ]} />,
  ];
}

function notifications(m: SettingsModel): Child[] {
  let test: string | undefined;
  if (m.notificationSent) {
    test = "Test notification sent.";
  } else if (m.notificationError !== undefined) {
    test = `Couldn’t send the test notification: ${m.notificationError}`;
  }
  return [
    <Section variant="grouped" title="Approvals" rows={[
      <Line label="Approval notifications"
        control={<Switch name="approval-notifications" pref="approvalNotifications" on={m.approvalNotifications} />}
        caption="Get alerts from all connected computers." />,
    ]} />,
    <Section variant="grouped" title="Tasks" rows={[
      <Line label="Tasks that need you"
        control={<Switch name="box-attention-notifications" pref="boxAttentionNotifications"
          on={m.boxAttentionNotifications} />} />,
    ]} />,
    <Section variant="grouped" rows={[
      <Line label="System notifications"
        control={<Button key="test-notification" title="Test Notification" disabled={m.testingNotification}
          onPress={() => sendSettings.page({ op: "testNotification" })} />}
        {...(test !== undefined ? { caption: test } : {})} />,
    ]} />,
  ];
}

function diagnostics(m: SettingsModel): Child[] {
  const paused = m.manualRefresh || m.launchGuestReadsDisabled;
  const recovery: Child[] = [
    <Line label="Pause automatic terminal reconnect after relaunch"
      control={<Switch name="pause-recovery" pref="pauseRecovery" on={m.pauseRecovery} />}
      caption={m.launchRecoveryDisabled
        ? "Automatic terminal reconnect is paused for this launch."
        : "Automatic terminal reconnect is enabled for this launch."} />,
  ];
  if (m.launchGuestReadsDisabled) {
    recovery.push(
      <Note variant="form">{"The launch override pauses guest detail reads, usage collection and terminal recovery until relaunch."}</Note>,
    );
    if (m.guestReadsOverride) {
      recovery.push(
        <col px={12} py={9}>
          <Button key="clear-launch-override" title="Clear launch override for next launch"
            onPress={() => sendSettings.page({ op: "setPref", pref: "guestReadsOverride", on: false })} />
        </col>,
      );
    }
  }
  const reads: Child[] = m.reads.map((r) => (
    <Line label={r.name}
      control={<text {...CAPTION} noWrap>{`${r.inFlight} in flight · ${r.finished} finished · ${r.cancelled} cancelled`}</text>} />
  ));
  reads.push(
    <Note variant="form">{"Counts cover this app’s scheduled read helpers. Explicit actions and live streams have separate lifetimes."}</Note>,
  );
  const sections: Child[] = [
    <Section variant="grouped" title="Automatic refresh" rows={[
      <Line label="Manual refresh for polled data"
        control={<Switch name="manual-refresh" pref="manualRefresh" on={m.manualRefresh} />}
        caption={`Manual mode pauses scheduled reads, including approval checks. Task events continue to arrive. Use ${m.refreshShortcut} to refresh the workspace and open the approval inbox to check requests.`} />,
      <Line label="Pause terminal and service inventory reads"
        control={<Switch name="pause-details" pref="pauseDetails" on={paused || m.pauseDetails} enabled={!paused} />} />,
      <Line label="Pause harness usage reads"
        control={<Switch name="pause-usage" pref="pauseUsage" on={paused || m.pauseUsage} enabled={!paused} />} />,
    ]} />,
    <Section variant="grouped" title="Terminal recovery" rows={recovery} />,
    <Section variant="grouped" title="Scheduled companion reads this session" rows={reads} />,
  ];
  const computers: Child[] = m.computers.map((c, i) => (
    <col key={`computer-${i}-${c.name}`} px={12} py={9} gap={4}>
      <row gap={8} align="center">
        <text size={13} weight={500} color="text" grow={1} noWrap truncate>{c.name}</text>
        <text {...CAPTION} noWrap>{c.status}</text>
      </row>
      <text {...CAPTION} color="text-secondary" wrap selectable>{`Route: ${c.route}`}</text>
      {c.failure !== undefined && <text {...CAPTION} color="text-secondary" wrap selectable>{c.failure}</text>}
    </col>
  ));
  computers.push(
    <Note variant="form">{"If connecting fails, copy these details and send them back. They hold no keys or tokens."}</Note>,
    <col px={12} py={9}>
      <row gap={8}>
        <Button key="copy-diagnostics" title="Copy Diagnostics" onPress={() => sendSettings.page({ op: "copyDiagnostics" })} />
        <Button key="reveal-diagnostics-log" title="Reveal diagnostics log" onPress={() => sendSettings.page({ op: "revealDiagnosticsLog" })} />
      </row>
    </col>,
    <Note variant="form">{"The diagnostics log records what the app decided and why: which task it took for Getting started, terminal attaches, sign-in states, harness checks and proposal reads. Names, ids and states only, never a key or token."}</Note>,
  );
  sections.push(<Section variant="grouped" title="Connections" rows={computers} />);
  if (m.legacyIdentityUsed) {
    sections.push(
      <Section variant="grouped" title="Iroh identity" rows={[
        <Note variant="form">{"This session used the existing CLI identity because the OS secure store was unavailable."}</Note>,
      ]} />,
    );
  } else if (m.identityFile !== "") {
    sections.push(
      <Section variant="grouped" title="Iroh identity" rows={[
        <Note variant="form">{"The OS secure store was unavailable, so this computer's identity is kept in a private file: " + m.identityFile + ". Keep that file: it is what you enrolled."}</Note>,
      ]} />,
    );
  }
  sections.push(
    <row>
      <Button key="restore-refresh" title="Restore normal refresh" onPress={() => sendSettings.page({ op: "restoreNormalRefresh" })} />
    </row>,
  );
  return sections;
}

const PAGES = { appearance, notifications, diagnostics, harnesses: catalog, credentials: catalog };

export function settingsPage(_view: unknown, m: SettingsModel) {
  if (m.page === "keybindings") {
    return keybindings(m);
  }
  if (m.page === "connections") {
    return connections(m);
  }
  return <Form>{PAGES[m.page](m)}</Form>;
}
