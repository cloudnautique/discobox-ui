// The Settings window's Appearance, Notifications and Diagnostics pages, from the `settings`
// area (src/ui/psycho/settings.rs). Every change goes through `setPref` and friends, which Rust
// re-checks and saves; copy is verbatim from discobox-ui (UX-SPEC §4).
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { Pref, SettingsModel, Theme } from "../model";
import { Button, CALLOUT_SEMIBOLD, CAPTION, MenuButton } from "../widgets";

const THEMES: Theme[] = ["system", "light", "dark"];
const THEME_TITLES = ["System", "Light", "Dark"];

/** A titled card of rows, as `.formStyle(.grouped)` draws a Section. */
function Section(p: { title?: string; rows: Child[] }) {
  const card: Child[] = [];
  p.rows.forEach((r, i) => {
    if (i > 0) {
      card.push(
        <row w="full" pl={12}>
          <box grow={1} h={1} fill="border" />
        </row>,
      );
    }
    card.push(r);
  });
  return (
    <col w="full" gap={6}>
      {p.title !== undefined && <text {...CALLOUT_SEMIBOLD} color="text-secondary" pl={4}>{p.title}</text>}
      <col w="full" radius={8} fill="canvas" border="border" borderWidth={1}>{card}</col>
    </col>
  );
}

function Caption({ text }: { text: string }) {
  return <text {...CAPTION} wrap w="full">{text}</text>;
}

/** One labelled row: the label on the left, its control on the right, a caption beneath. */
function Line(p: { label: string; control: Child; caption?: string }) {
  return (
    <col px={12} py={9} gap={4}>
      <row w="full" gap={12} align="center">
        <text size={13} color="text" noWrap grow={1}>{p.label}</text>
        {p.control}
      </row>
      {p.caption !== undefined && <Caption text={p.caption} />}
    </col>
  );
}

/** A row that is only words. */
function Note({ text }: { text: string }) {
  return (
    <col px={12} py={9}>
      <Caption text={text} />
    </col>
  );
}

function Switch(p: { name: string; pref: Pref; on: boolean; enabled?: boolean }) {
  return (
    <switch name={p.name} label={p.name} on={p.on} enabled={p.enabled ?? true}
      onToggle={() => dispatch({ type: "setPref", pref: p.pref, on: !p.on })} />
  );
}

function appearance(m: SettingsModel): Child[] {
  const computer = m.mac ? "your Mac’s" : "your computer’s";
  return [
    <Section title="Appearance" rows={[
      <Line label="Theme"
        control={<segmented name="appearance-theme" options={THEME_TITLES} selected={THEMES.indexOf(m.theme)} w={220}
          onPick={(e) => dispatch({ type: "setTheme", theme: THEMES[e.index]! })} />}
        caption={`System follows ${computer} appearance. Applies to app windows and dialogs; terminal palettes stay independent.`} />,
    ]} />,
    <Section title="Terminals" rows={[
      <Line label="Confirm before closing a shell"
        control={<Switch name="confirm-shell-close" pref="confirmShellClose" on={m.confirmShellClose} />}
        caption="Closing a shell ends its running process. Additional agent terminals always require confirmation." />,
    ]} />,
    <Section title="Inspector" rows={[
      <Line label="When inspector is collapsed"
        control={<MenuButton key="inspector-collapsed" title={m.compactRail ? "Show compact rail" : "Hide completely"}
          onPress={() => dispatch({ type: "compactRailMenu" })} />}
        caption="The compact rail keeps the selected box’s services one click away. Change Toggle Inspector in Keybindings to customize its shortcut." />,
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
    <Section title="Approvals" rows={[
      <Line label="Approval notifications"
        control={<Switch name="approval-notifications" pref="approvalNotifications" on={m.approvalNotifications} />}
        caption="Get alerts from all connected computers." />,
    ]} />,
    <Section title="Boxes" rows={[
      <Line label="Boxes that need you"
        control={<Switch name="box-attention-notifications" pref="boxAttentionNotifications"
          on={m.boxAttentionNotifications} />} />,
    ]} />,
    <Section rows={[
      <Line label="System notifications"
        control={<Button key="test-notification" title="Test Notification" disabled={m.testingNotification}
          onPress={() => dispatch({ type: "testNotification" })} />}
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
      <Note text="The launch override pauses guest detail reads, usage collection and terminal recovery until relaunch." />,
    );
    if (m.guestReadsOverride) {
      recovery.push(
        <col px={12} py={9}>
          <Button key="clear-launch-override" title="Clear launch override for next launch"
            onPress={() => dispatch({ type: "setPref", pref: "guestReadsOverride", on: false })} />
        </col>,
      );
    }
  }
  const reads: Child[] = m.reads.map((r) => (
    <Line label={r.name}
      control={<text {...CAPTION} noWrap>{`${r.inFlight} in flight · ${r.finished} finished · ${r.cancelled} cancelled`}</text>} />
  ));
  reads.push(
    <Note text="Counts cover this app’s scheduled read helpers. Explicit actions and live streams have separate lifetimes." />,
  );
  const sections: Child[] = [
    <Section title="Automatic refresh" rows={[
      <Line label="Manual refresh for polled data"
        control={<Switch name="manual-refresh" pref="manualRefresh" on={m.manualRefresh} />}
        caption={`Manual mode pauses scheduled reads, including approval checks. Box events continue to arrive. Use ${m.refreshShortcut} to refresh the workspace and open the approval inbox to check requests.`} />,
      <Line label="Pause terminal and service inventory reads"
        control={<Switch name="pause-details" pref="pauseDetails" on={paused || m.pauseDetails} enabled={!paused} />} />,
      <Line label="Pause harness usage reads"
        control={<Switch name="pause-usage" pref="pauseUsage" on={paused || m.pauseUsage} enabled={!paused} />} />,
    ]} />,
    <Section title="Terminal recovery" rows={recovery} />,
    <Section title="Scheduled companion reads this session" rows={reads} />,
  ];
  if (m.legacyIdentityUsed) {
    sections.push(
      <Section title="Iroh identity" rows={[
        <Note text="This session used the existing CLI identity because the OS secure store was unavailable." />,
      ]} />,
    );
  }
  sections.push(
    <row>
      <Button key="restore-refresh" title="Restore normal refresh" onPress={() => dispatch({ type: "restoreNormalRefresh" })} />
    </row>,
  );
  return sections;
}

const PAGES = { appearance, notifications, diagnostics };

/** A grouped form: sections on the surface, scrolling as one. */
export function settingsPage(_view: unknown, m: SettingsModel) {
  return (
    <box w="full" grow={1} minH={0} scrollY>
      <col w="full" px={24} py={20} gap={18}>{PAGES[m.page](m)}</col>
    </box>
  );
}
