// GitHub accounts (prototype, mocked): Credentials as the logins Discobox may use. From
// src/ui/psycho/identities.rs.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { AccountRow, FlowModel, IdentitiesModel } from "../model";
import { Btn, Dot, Label, T } from "../shell/kit";

const INTRO = "The GitHub logins Discobox can act as. Connect one by signing in on github.com; Discobox keeps it signed in, so boxes keep working with this app closed.";

function Pill(p: { children: string; tone?: "ok" | "warn" | "bad" }) {
  const tone = p.tone;
  return (
    <row h={18} px={7} gap={5} center radius={9} fill="canvas" border={tone === "bad" ? "accent" : "border"} borderWidth={1}>
      {tone !== undefined && <Dot size={6} color={tone === "ok" ? "success" : "accent"} />}
      <text size={10.5} color={tone === "bad" ? "accent" : "text-secondary"} noWrap>{p.children}</text>
    </row>
  );
}

function Account({ a }: { a: AccountRow }) {
  return (
    <row key={`account-${a.id}`} w="full" h={44} px={14} gap={12} align="center" role="group" label={`${a.login}, ${a.kind}, ${a.status}`}>
      <col w={170} gap={1}>
        <text size={13} weight={600} color="text" noWrap truncate>{a.login}</text>
        <text {...T.caption} noWrap>{a.kind}</text>
      </col>
      <row grow={1} minW={0} gap={6} align="center">
        {a.orgs.map((o) => <Pill key={`org-${a.id}-${o}`}>{o}</Pill>)}
      </row>
      <Pill tone={a.tone as "ok" | "warn" | "bad"}>{a.status}</Pill>
      <row w={190} gap={8} align="center">
        <box grow={1} />
        {a.reconnect && <Btn k={`reconnect-${a.id}`} kind={a.ended ? "primary" : "secondary"} onPress={() => dispatch({ type: "identityReconnect", id: a.id })}>Reconnect</Btn>}
        <Btn k={`remove-${a.id}`} kind="ghost" onPress={() => dispatch({ type: "identityRemove", id: a.id })}>Remove</Btn>
      </row>
    </row>
  );
}

function Device({ f, animate, demo }: { f: FlowModel; animate: boolean; demo: boolean }) {
  const who = f.bot ? "a bot login" : "your login";
  if (f.stage === "connected") {
    return (
      <col key="flow" w="full" pad={16} gap={8} radius={10} fill="surface" border="border" borderWidth={1}>
        <row gap={8} align="center"><Dot color="success" /><text size={13} weight={600} color="text">{`Connected as ${f.login ?? ""}`}</text></row>
        <text {...T.caption} wrap>Discobox keeps this login signed in. Give it to a box or a manager when you approve its access.</text>
        <row><Btn k="flow-done" kind="primary" onPress={() => dispatch({ type: "identityCancel" })}>Done</Btn></row>
      </col>
    );
  }
  return (
    <col key="flow" w="full" pad={16} gap={10} radius={10} fill="surface" border="border" borderWidth={1}>
      <text size={13} weight={600} color="text">{f.reconnecting ? "Reconnect GitHub" : `Connect ${who}`}</text>
      <text {...T.caption} wrap>
        {f.bot
          ? "Sign in to github.com as the bot, not as you: use a private window, or sign out first. Then enter this code."
          : "Open GitHub, then enter this code."}
      </text>
      <row gap={14} align="center">
        <row h={44} px={16} center radius={8} fill="canvas" border="border" borderWidth={1}>
          <text size={22} weight={600} mono color="text" selectable>{f.code}</text>
        </row>
        <Btn k="flow-open" kind={f.opened ? "secondary" : "primary"} onPress={() => dispatch({ type: "identityOpenDevice" })}>Open github.com/login/device</Btn>
      </row>
      <row gap={8} align="center">
        <statusLight light="on" working animate={animate} />
        <text {...T.caption}>{f.code === "" ? "Asking GitHub for a code…" : f.opened ? "Waiting for you to approve on GitHub…" : "The code works for 15 minutes."}</text>
      </row>
      <row gap={10} align="center">
        {demo && <Btn k="flow-simulate" help="Demo only: stands in for approving on github.com" onPress={() => dispatch({ type: "identityApprove" })}>Simulate approve</Btn>}
        <Btn k="flow-cancel" kind="ghost" onPress={() => dispatch({ type: "identityCancel" })}>Cancel</Btn>
      </row>
    </col>
  );
}

const PERMISSIONS: [string, string][] = [
  ["Contents", "Read and write"],
  ["Pull requests", "Read and write"],
  ["Issues", "Read and write"],
  ["Metadata", "Read-only"],
];

function StepRow(p: { n: number; at: number; title: string; children?: Child }) {
  const state = p.n < p.at ? "done" : p.n === p.at ? "now" : "next";
  return (
    <row key={`setup-step-${p.n}`} w="full" gap={12} align="start" opacity={state === "next" ? 0.5 : 1}>
      <row w={22} h={22} radius={11} center fill={state === "done" ? "text" : "canvas"} border={state === "now" ? "accent" : "border"} borderWidth={1}>
        <text size={11} weight={700} color={state === "done" ? "canvas" : "text"}>{state === "done" ? "✓" : String(p.n)}</text>
      </row>
      <col grow={1} minW={0} gap={6}>
        <text size={13} weight={600} color="text">{p.title}</text>
        {state === "now" && p.children}
      </col>
    </row>
  );
}

function AppSetup({ m }: { m: IdentitiesModel }) {
  const stage = m.app;
  const at = stage === "start" ? 1 : stage === "device" ? 2 : 3;
  return (
    <col key="app-setup" w="full" pad={16} gap={14} radius={10} fill="surface" border="accent" borderWidth={1}>
      <col gap={4}>
        <text size={15} weight={600} color="text">Set up your GitHub app</text>
        <text {...T.caption} wrap>
          Discobox signs in to GitHub through an app that you own, so nothing is shared with anyone else and there is no secret to keep. It takes three steps, once.
        </text>
      </col>
      <StepRow n={1} at={at} title="Create the app on GitHub">
        <text {...T.caption} wrap>Discobox opens GitHub with everything filled in. You review it and press “Create GitHub app”.</text>
        <col gap={3} w="full" pad={10} radius={8} fill="canvas" border="border" borderWidth={1}>
          <text {...T.label}>WHAT IT ASKS FOR</text>
          {PERMISSIONS.map(([k, v]) => (
            <row key={`perm-${k}`} w="full" gap={8}><text size={12} color="text" w={120}>{k}</text><text size={12} color="text-secondary">{v}</text></row>
          ))}
          <text {...T.caption} wrap>Installable by any account, so your orgs can add it. No webhook. Name: discobox-wmaxwell (you can change it).</text>
        </col>
        <row gap={10} align="center">
          <Btn k="app-create" kind="primary" disabled={m.busy !== undefined} onPress={() => dispatch({ type: "identityAppStep" })}>Create on GitHub</Btn>
          {m.busy !== undefined && at === 1 && <text {...T.caption}>{m.busy}</text>}
        </row>
      </StepRow>
      <StepRow n={2} at={at} title="Turn on Device Flow">
        <text {...T.caption} wrap>GitHub can’t switch this on for us. In the app’s settings, tick “Enable Device Flow” and save.</text>
        <row gap={8}>
          <Btn k="app-open-settings" kind="primary" onPress={() => dispatch({ type: "identityOpenSettings" })}>Open the app’s settings</Btn>
          <Btn k="app-check-device" disabled={m.busy !== undefined} onPress={() => dispatch({ type: "identityAppStep" })}>Check it</Btn>
          {m.busy !== undefined && at === 2 && <text {...T.caption}>{m.busy}</text>}
        </row>
        <text {...T.caption} color="text-tertiary" wrap>Check it asks GitHub for a sign-in code. If Device Flow is still off, it says so here.</text>
      </StepRow>
      <StepRow n={3} at={at} title="Install it where you work">
        <text {...T.caption} wrap>Install the app on your own account and on each org whose repositories it should reach. An org owner has to approve it.</text>
        <row gap={8}>
          <Btn k="app-install" kind="primary" onPress={() => dispatch({ type: "identityOpenInstall" })}>Open the install page</Btn>
          <Btn k="app-installed" onPress={() => dispatch({ type: "identityAppStep" })}>I’ve installed it</Btn>
        </row>
      </StepRow>
    </col>
  );
}

function AppLine({ name }: { name: string }) {
  return (
    <row key="app-line" w="full" px={14} h={40} gap={10} align="center" radius={10} fill="surface" border="border" borderWidth={1}>
      <Dot color="success" size={7} />
      <text size={12} weight={600} color="text">Your GitHub app</text>
      <text size={12} color="text-secondary" mono noWrap>{name}</text>
      <box grow={1} />
      <Btn k="app-reset" kind="ghost" help="Prototype only: shows the setup again" onPress={() => dispatch({ type: "identityAppReset" })}>Set up again</Btn>
    </row>
  );
}

export function identitiesPage(_view: unknown, m: IdentitiesModel) {
  const rows: Child[] = m.accounts.map((a) => <Account a={a} />);
  return (
    <col key="identities-page" w="full" grow={1} minH={0} px={40} py={28} gap={14} scrollY fill="canvas" align="center">
      <col w="full" maxW={980} gap={14}>
        <col w="full" gap={6}>
          <text size={22} weight={600} color="text" role="heading" label="GitHub accounts">GitHub accounts</text>
          <text size={13} color="text-secondary" wrap>{INTRO}</text>
        </col>
        {m.app === "ready" ? <AppLine name={m.demo ? "discobox-wmaxwell" : m.appName} /> : <AppSetup m={m} />}
        {m.error !== undefined && <text size={12} color="accent" wrap>{m.error}</text>}
        <row w="full" gap={8} align="center" opacity={m.app === "ready" ? 1 : 0.45}>
          <Label>Accounts</Label>
          <box grow={1} />
          <Btn k="connect-github" kind="primary" disabled={m.app !== "ready"} onPress={() => dispatch({ type: "identityConnect", bot: false })}>Connect GitHub</Btn>
          <Btn k="connect-bot" disabled={m.app !== "ready"} onPress={() => dispatch({ type: "identityConnect", bot: true })}>Connect a bot login</Btn>
          <Btn k="add-token" kind="ghost" disabled={m.app !== "ready"} onPress={() => dispatch({ type: "identityAddToken" })}>Add a token</Btn>
        </row>
        {m.ended !== undefined && (
          <row key="ended-banner" w="full" px={14} py={10} gap={12} align="center" radius={10} fill="surface" border="accent" borderWidth={1}>
            <Dot color="accent" />
            <col grow={1} minW={0} gap={2}>
              <text size={13} weight={600} color="text" wrap>
                {m.ended.count > 1 ? `${m.ended.count} GitHub sign-ins have ended` : `${m.ended.login}’s GitHub sign-in has ended`}
              </text>
              <text {...T.caption} wrap>
                GitHub no longer accepts it: the access token ran out and it could not be refreshed. Boxes using it get “401 Unauthorized” until you connect it again.
              </text>
            </col>
            <Btn k="banner-reconnect" kind="primary" onPress={() => dispatch({ type: "identityReconnect", id: m.ended!.id })}>{`Reconnect ${m.ended.login}`}</Btn>
          </row>
        )}
        {m.flow !== undefined && <Device f={m.flow} animate={m.animate} demo={m.demo} />}
        {rows.length > 0
          ? <col w="full" radius={10} fill="surface" border="border" borderWidth={1}>{rows}</col>
          : <text {...T.caption}>No GitHub accounts yet. Connect one to give boxes access as you, or as a bot.</text>}
        <row w="full" gap={10} align="center">
          {m.demo && <Btn k="break" kind="ghost" help="Demo only: ends the first login that refreshes itself" onPress={() => dispatch({ type: "identityBreak" })}>Simulate a login ending</Btn>}
        </row>
        <text {...T.caption} color="text-tertiary" wrap>A login that no box uses for six months signs out. Pasted tokens never refresh: replace them before they end.</text>
      </col>
    </col>
  );
}
