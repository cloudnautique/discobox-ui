// Settings ▸ Credentials, GitHub section: your GitHub app, the logins Discobox may act as, and
// pasted tokens. From src/ui/psycho/github.rs. A login is an `oauth` secret the computer keeps
// signed in, so boxes keep working with this app closed.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { AccountRow, AppRow, CatalogPage, FlowModel, GithubModel } from "../model";
import { CALLOUT_SEMIBOLD, CAPTION, HEADLINE } from "../kit/text";
import { Button } from "../kit/buttons";
import { Section } from "../kit/cards";
import { Note } from "../kit/notes";

const INTRO =
  "The GitHub logins Discobox can act as. Connect one by signing in on github.com; the computer keeps it signed in, so boxes keep working with this app closed.";
const FORGETS = "This forgets the app here. If it still exists on GitHub, delete it there too.";

function Dot({ tone }: { tone: string }) {
  return <box w={7} h={7} radius={4} fill={tone === "ok" ? "success" : "accent"} />;
}

function StepRow(p: { n: number; at: number; title: string; children?: Child }) {
  const state = p.n < p.at ? "done" : p.n === p.at ? "now" : "next";
  return (
    <row w="full" gap={10} align="start" opacity={state === "next" ? 0.5 : 1}>
      <row w={20} h={20} radius={10} center fill={state === "done" ? "text" : "canvas"} border={state === "now" ? "accent" : "border"} borderWidth={1}>
        <text size={10.5} weight={700} color={state === "done" ? "canvas" : "text"}>{state === "done" ? "✓" : String(p.n)}</text>
      </row>
      <col grow={1} minW={0} gap={6}>
        <text {...CALLOUT_SEMIBOLD}>{p.title}</text>
        {state === "now" && p.children}
      </col>
    </row>
  );
}

function AppSetup({ m }: { m: GithubModel }) {
  const at = m.app === "start" ? 1 : m.app === "device" ? 2 : 3;
  const busy = m.busy !== undefined;
  return (
    <col w="full" pad={14} gap={12} radius={8} fill="canvas" border="accent" borderWidth={1}>
      <col gap={3}>
        <text {...HEADLINE}>{m.cardName === "" ? "Set up a GitHub app" : `Set up ${m.cardName}`}</text>
        <text {...CAPTION} wrap>Discobox signs in to GitHub through an app that you own, so nothing is shared and there is no secret to keep. Three steps, once for each app.</text>
      </col>
      <StepRow n={1} at={at} title={m.existing ? "Use an app you already have" : "Create the app on GitHub"}>
        {m.existing ? (
          <col gap={6}>
            <text {...CAPTION} wrap>Already have an app, for example from another Mac, an earlier try, or one you built by hand on GitHub? Tell Discobox which it is. Nothing is assumed about it, and no client secret is needed. After you add it, Discobox asks GitHub for a sign-in code to check it.</text>
            <text {...CAPTION}>App address or slug</text>
            {at === 1 && <slot name="github-existing-url" />}
            {m.existingAddressProblem !== undefined ? <text {...CAPTION} color="accent" wrap>{m.existingAddressProblem}</text> : <text {...CAPTION} color="text-tertiary" wrap>Its page (https://github.com/apps/your-app), its settings page, or just the slug.</text>}
            <text {...CAPTION}>Client ID</text>
            {at === 1 && <slot name="github-existing-id" />}
            {m.existingIdProblem !== undefined ? <text {...CAPTION} color="accent" wrap>{m.existingIdProblem}</text> : <text {...CAPTION} color="text-tertiary" wrap>On the App’s settings page, under “About”. It starts with Iv1. or Iv23.</text>}
            <text {...CAPTION}>Owner</text>
            <row gap={8} align="center">
              <switch name="github-existing-org" on={m.existingOrg} label="Owned by an organisation" onToggle={() => dispatch({ type: "identityToggleExistingOrg" })} />
              <text {...CAPTION}>{m.existingOrg ? "An organisation owns it" : "My account owns it"}</text>
            </row>
            {m.existingOrg && at === 1 && <slot name="github-existing-owner" />}
            {m.existingOwnerProblem !== undefined && <text {...CAPTION} color="accent" wrap>{m.existingOwnerProblem}</text>}
            <text {...CAPTION}>Who can install it</text>
            <row gap={8} align="center">
              <switch name="github-existing-public" on={m.cardPublic} label="Any account can install it" onToggle={() => dispatch({ type: "identityTogglePublic" })} />
              <text {...CAPTION}>{m.cardPublic ? "Any account" : "Only the owner"}</text>
            </row>
            <text {...CAPTION}>A hand-made App needs:</text>
            {m.existingChecklist.map((line) => <text {...CAPTION} color="text-tertiary" wrap>{`• ${line}`}</text>)}
            <row gap={10} align="center">
              <Button key="app-existing-add" title="Add this app" variant="prominent" disabled={busy} onPress={() => dispatch({ type: "identityAddExisting" })} />
              <Button key="app-existing-back" title="Create a new app instead" onPress={() => dispatch({ type: "identityUseExisting" })} />
              {m.canClose && <Button key="app-close-existing" title="Cancel" onPress={() => dispatch({ type: "identityCloseCard" })} />}
              {busy && at === 1 && <text {...CAPTION}>{m.busy}</text>}
            </row>
          </col>
        ) : (
          <col gap={6}>
          <text {...CAPTION} wrap>{`Discobox opens GitHub with everything filled in; you press “Create GitHub app”. It asks for: ${m.cardPermissions} No webhook.`}</text>
          <text {...CAPTION}>App name</text>
          {at === 1 && <slot name="github-app-name" />}
          <text {...CAPTION} color="text-tertiary" wrap>Must be unique on GitHub, and is shown to people who approve the app. One app serves every computer, so it isn’t named for this one.</text>
          <text {...CAPTION}>Owner</text>
          {at === 1 && <slot name="github-app-owner" />}
          <text {...CAPTION} color="text-tertiary" wrap>Your own login, or the name of an org that should own the app. For an org you need to be one of its owners.</text>
          <text {...CAPTION} wrap>{m.cardInstall}</text>
          {at === 1 && (
            <row gap={8} align="center">
              <switch name="github-app-public" on={m.cardPublic} label="Let other accounts install it" onToggle={() => dispatch({ type: "identityTogglePublic" })} />
              <text {...CAPTION}>Let other accounts install it</text>
            </row>
          )}
          {at === 1 && (
            <row gap={8} align="center">
              <switch name="github-app-admin" on={m.cardAdmin} label="Let it create repositories and forks" onToggle={() => dispatch({ type: "identityToggleAdmin" })} />
              <text {...CAPTION}>Let it create repositories and forks</text>
            </row>
          )}
          {m.cardWarn && <text {...CAPTION} color="accent" wrap>A private app can only be installed on its owner. Create one owned by the org.</text>}
          <row gap={10} align="center">
            <Button key="app-create" title="Create on GitHub" variant="prominent" disabled={busy} onPress={() => dispatch({ type: "identityAppStep" })} />
            {m.canClose && <Button key="app-close" title="Cancel" onPress={() => dispatch({ type: "identityCloseCard" })} />}
            {busy && at === 1 && <text {...CAPTION}>{m.busy}</text>}
          </row>
            {at === 1 && <Button key="app-use-existing" title="Use an existing app" onPress={() => dispatch({ type: "identityUseExisting" })} />}
          </col>
        )}
      </StepRow>
      <StepRow n={2} at={at} title="Turn on Device Flow, and expiring tokens">
        <text {...CAPTION} wrap>On the app’s settings page on GitHub, tick “Enable Device Flow” and make sure “Expire user authorization tokens” is ticked, then save. GitHub can’t switch these on for us.</text>
        <row gap={8} align="center">
          <Button key="app-open-settings" title="Open the app’s settings" variant="prominent" onPress={() => dispatch({ type: "identityOpenSettings" })} />
          <Button key="app-check-device" title="Check it" disabled={busy} onPress={() => dispatch({ type: "identityAppStep" })} />
          {busy && at === 2 && <text {...CAPTION}>{m.busy}</text>}
        </row>
        <text {...CAPTION} color="text-tertiary" wrap>Check it asks GitHub for a sign-in code. If Device Flow is still off, it says so here. If the app is gone from GitHub, it says that too.</text>
      </StepRow>
      <StepRow n={3} at={at} title="Install it where you work">
        <text {...CAPTION} wrap>{m.cardPublic ? "Install the app on your own account and on each org whose repositories it should reach. An org owner has to approve it." : `${m.cardInstall} Install it there, and nowhere else: an app that isn’t public can’t be installed on another account.`}</text>
        {m.cardWarn && <text {...CAPTION} color="accent" wrap>A private app can only be installed on its owner. Create one owned by the org.</text>}
        <row gap={8}>
          <Button key="app-install" title="Open the install page" variant="prominent" onPress={() => dispatch({ type: "identityOpenInstall" })} />
          <Button key="app-installed" title="I’ve installed it" onPress={() => dispatch({ type: "identityAppStep" })} />
        </row>
      </StepRow>
      {at > 1 && (
        <row w="full" gap={10} align="center">
          <Button key="app-start-over" title="Start over" onPress={() => dispatch({ type: "identityAppReset" })} />
          <text {...CAPTION} color="text-tertiary" wrap grow={1}>{FORGETS}</text>
        </row>
      )}
    </col>
  );
}

function AppItem({ a }: { a: AppRow }) {
  return (
    <col px={12} py={9} gap={6} key={`app-${a.clientId}`}>
      <row w="full" gap={10} align="center">
        <col grow={1} minW={0} gap={1}>
          <text {...CALLOUT_SEMIBOLD} noWrap truncate>{a.name}</text>
          <text {...CAPTION} noWrap>{`Owner: ${a.owner} · ${a.public ? "any account can install it" : "private"} · ${a.logins === 1 ? "1 login" : `${a.logins} logins`}`}</text>
        </col>
        <Pill text={a.status} tone={a.tone} />
        <row gap={6} align="center">
          {a.unfinished && <Button key={`app-continue-${a.clientId}`} title="Continue setup" variant="prominent" onPress={() => dispatch({ type: "identityContinueApp", clientId: a.clientId })} />}
          {(a.missing || a.suspected) && <Button key={`app-check-${a.clientId}`} title={a.checking ? "Checking…" : "Check again"} disabled={a.checking} onPress={() => dispatch({ type: "identityCheckAgain", clientId: a.clientId })} />}
          {a.missing && <Button key={`app-again-${a.clientId}`} title="Set up again" variant="prominent" onPress={() => dispatch({ type: "identitySetUpAgain", clientId: a.clientId })} />}
          <Button key={`app-remove-${a.clientId}`} title="Remove from Discobox" onPress={() => dispatch({ type: "identityRemoveApp", clientId: a.clientId })} />
        </row>
      </row>
      {a.suspected && (
        <text {...CAPTION} color="accent" wrap>GitHub didn’t recognise this app once. That can be a network or GitHub problem, so nothing was changed. “Check again” asks once more.</text>
      )}
      {a.missing && (
        <text {...CAPTION} color="accent" wrap>GitHub doesn’t have this app any more; it was probably deleted there. Logins made through it need a new app. “Check again” asks GitHub once more, in case it was a mistake. “Set up again” forgets it here and starts a new one.</text>
      )}
    </col>
  );
}

function Pill({ text, tone }: { text: string; tone?: string }) {
  return (
    <row h={18} px={7} gap={5} center radius={9} fill="canvas" border="border" borderWidth={1}>
      {tone !== undefined && <Dot tone={tone} />}
      <text size={10.5} color="text-secondary" noWrap>{text}</text>
    </row>
  );
}

function Account({ a }: { a: AccountRow }) {
  const token = a.kind === "pasted token";
  return (
    <col px={12} py={9} gap={6} key={`account-${a.id}`}>
      <row w="full" gap={10} align="center">
        <col grow={1} minW={0} gap={1}>
          <text {...CALLOUT_SEMIBOLD} noWrap truncate>{a.login}</text>
          <text {...CAPTION} noWrap truncate>{a.app === "" ? a.kind : `${a.kind} · through ${a.app}`}</text>
        </col>
        <Pill text={a.status} tone={a.tone} />
        <row gap={6} align="center">
          {a.reconnect && !token && <Button key={`reconnect-${a.id}`} title="Reconnect" variant={a.ended ? "prominent" : "compact"} onPress={() => dispatch({ type: "identityReconnect", id: a.id })} />}
          {token && <Button key={`details-${a.id}`} title="Details…" onPress={() => dispatch({ type: "openCredential", id: a.id, mode: "details" })} />}
          {token && <Button key={`rotate-${a.id}`} title="Rotate token…" onPress={() => dispatch({ type: "openCredential", id: a.id, mode: "rotate" })} />}
          <Button key={`remove-${a.id}`} title="Remove" onPress={() => dispatch({ type: "identityRemove", id: a.id })} />
        </row>
      </row>
      {a.needsApp && <text {...CAPTION} color="accent" wrap>The app this came through is gone from GitHub, so it can’t refresh. Reconnect it through another app.</text>}
      {a.orgs.length > 0 && (
        <row w="full" gap={5} align="center" wrap>
          {a.orgs.map((o) => <Pill key={`org-${a.id}-${o}`} text={o} />)}
        </row>
      )}
    </col>
  );
}

function Device({ f, m }: { f: FlowModel; m: GithubModel }) {
  if (f.stage === "connected") {
    return (
      <col w="full" pad={14} gap={8} radius={8} fill="canvas" border="border" borderWidth={1}>
        <row gap={8} align="center"><Dot tone="ok" /><text {...HEADLINE}>{`Connected as ${f.login ?? ""}`}</text></row>
        <text {...CAPTION} wrap>The computer keeps this signed in. Give it to a box or a manager when you approve its access.</text>
        <row><Button key="flow-done" title="Done" variant="prominent" onPress={() => dispatch({ type: "identityCancel" })} /></row>
      </col>
    );
  }
  if (f.stage === "choose") {
    return (
      <col w="full" pad={14} gap={9} radius={8} fill="canvas" border="border" borderWidth={1}>
        <text {...HEADLINE}>Which GitHub app?</text>
        <text {...CAPTION} wrap>Sign in through the app that owns the repositories you want boxes to reach.</text>
        {f.apps.map((a) => (
          <row w="full" gap={10} align="center" key={`choose-${a.clientId}`}>
            <col grow={1} minW={0} gap={1}>
              <text {...CALLOUT_SEMIBOLD} noWrap truncate>{a.name}</text>
              <text {...CAPTION} noWrap>{`Owner: ${a.owner}`}</text>
            </col>
            <Button key={`choose-with-${a.clientId}`} title="Sign in with this app" variant="prominent" onPress={() => dispatch({ type: "identityConnectWith", clientId: a.clientId, bot: f.bot, again: f.again ?? null })} />
          </row>
        ))}
        <row><Button key="choose-cancel" title="Cancel" onPress={() => dispatch({ type: "identityCancel" })} /></row>
      </col>
    );
  }
  const who = f.bot ? "a bot login" : "your login";
  return (
    <col w="full" pad={14} gap={9} radius={8} fill="canvas" border="border" borderWidth={1}>
      <text {...HEADLINE}>{f.reconnecting ? "Reconnect GitHub" : `Connect ${who}`}</text>
      <text {...CAPTION} wrap>
        {f.bot ? "Sign in to github.com as the bot, not as you: use a private window, or sign out first. Then enter this code." : "Open GitHub, then enter this code."}
      </text>
      {f.app !== "" && <text {...CAPTION} color="text-tertiary">{`Signing in through ${f.app}.`}</text>}
      <row gap={12} align="center">
        <row h={38} px={14} center radius={6} fill="surface" border="border" borderWidth={1}>
          <text size={20} weight={600} mono color="text" selectable>{f.code === "" ? "…" : f.code}</text>
        </row>
        <Button key="flow-open" title="Open github.com/login/device" variant={!f.opened ? "prominent" : "compact"} disabled={f.code === ""} onPress={() => dispatch({ type: "identityOpenDevice" })} />
      </row>
      <row gap={8} align="center">
        <statusLight light="on" working animate={m.animate} />
        <text {...CAPTION}>{f.code === "" ? "Asking GitHub for a code…" : f.opened ? "Waiting for you to approve on GitHub…" : "The code works for 15 minutes."}</text>
      </row>
      <row gap={8} align="center">
        {m.demo && <Button key="flow-simulate" title="Simulate approve" help="Demo only: stands in for approving on github.com" onPress={() => dispatch({ type: "identityApprove" })} />}
        <Button key="flow-cancel" title="Cancel" onPress={() => dispatch({ type: "identityCancel" })} />
      </row>
    </col>
  );
}

function TokenForm() {
  return (
    <col w="full" pad={14} gap={9} radius={8} fill="canvas" border="border" borderWidth={1}>
      <text {...HEADLINE}>Add a token</text>
      <text {...CAPTION} wrap>A personal access token you made on GitHub. It never refreshes, so replace it before it ends. It goes to the computer, not into a box.</text>
      <text {...CAPTION}>Token</text>
      <slot name="github-token" />
      <text {...CAPTION}>Where it may be used: an owner such as acme, or one repository such as acme/web</text>
      <slot name="github-scope" />
      <row gap={8}>
        <Button key="token-save" title="Save token" variant="prominent" onPress={() => dispatch({ type: "identitySaveToken" })} />
        <Button key="token-cancel" title="Cancel" onPress={() => dispatch({ type: "identityCancel" })} />
      </row>
    </col>
  );
}

export function github(m: GithubModel, c: CatalogPage): Child[] {
  const out: Child[] = [
    <col w="full" gap={4}>
      <text {...HEADLINE}>GitHub</text>
      <text {...CAPTION} wrap>{INTRO}</text>
    </col>,
  ];
  if (m.app !== "closed") out.push(<AppSetup m={m} />);
  if (m.apps.length > 0) {
    out.push(
      <row w="full" gap={8} align="center">
        <text {...CALLOUT_SEMIBOLD} grow={1}>GitHub apps</text>
        {m.app === "closed" && <Button key="app-add" title="Add another GitHub App" onPress={() => dispatch({ type: "identityAddApp" })} />}
      </row>,
      <Section variant="grouped" rows={m.apps.map((a) => <AppItem a={a} />)} />,
      <text {...CAPTION} color="text-tertiary" wrap>{`Remove from Discobox: ${FORGETS}`}</text>,
    );
  }
  if (m.error !== undefined) out.push(<text {...CAPTION} color="accent" wrap>{m.error}</text>);
  if (m.ended !== undefined) {
    const e = m.ended;
    out.push(
      <row w="full" px={12} py={9} gap={10} align="center" radius={8} fill="canvas" border="accent" borderWidth={1}>
        <Dot tone="bad" />
        <col grow={1} minW={0} gap={2}>
          <text {...CALLOUT_SEMIBOLD} wrap>{e.count > 1 ? `${e.count} GitHub sign-ins have ended` : `${e.login}’s GitHub sign-in has ended`}</text>
          <text {...CAPTION} wrap>GitHub no longer accepts it: the access token ran out and could not be refreshed. Boxes using it get “401 Unauthorized” until you connect it again.</text>
        </col>
        <Button key="banner-reconnect" title={`Reconnect ${e.login}`} variant="prominent" onPress={() => dispatch({ type: "identityReconnect", id: e.id })} />
      </row>,
    );
  }
  const off = !m.ready || !c.connected;
  out.push(
    <row w="full" gap={8} align="center" opacity={off ? 0.5 : 1}>
      <text {...CALLOUT_SEMIBOLD} grow={1}>Accounts</text>
      <Button key="connect-github" title="Connect GitHub" variant="prominent" disabled={off} onPress={() => dispatch({ type: "identityConnect", bot: false })} />
      <Button key="connect-bot" title="Connect a bot login" disabled={off} onPress={() => dispatch({ type: "identityConnect", bot: true })} />
      <Button key="add-token" title="Add a token" disabled={!c.connected} onPress={() => dispatch({ type: "identityAddToken" })} />
    </row>,
  );
  if (m.flow !== undefined) out.push(<Device f={m.flow} m={m} />);
  if (m.tokenForm) out.push(<TokenForm />);
  out.push(
    <Section variant="grouped" rows={m.accounts.length > 0 ? m.accounts.map((a) => <Account a={a} />) : [<Note variant="form">{"No GitHub accounts yet. Connect one to give boxes access as you, or as a bot."}</Note>]} />,
  );
  if (m.demo) {
    out.push(<row><Button key="break" title="Simulate a login ending" help="Demo only" onPress={() => dispatch({ type: "identityBreak" })} /></row>);
  }
  out.push(<text {...CAPTION} color="text-tertiary" wrap>A login that no box uses for six months signs out. Pasted tokens never refresh: replace them before they end.</text>);
  return out;
}
