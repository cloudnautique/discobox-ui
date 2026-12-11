// GitHub accounts (prototype, mocked): Credentials as the logins Discobox may use. From
// src/ui/psycho/identities.rs.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { AccountRow, FlowModel, IdentitiesModel } from "../model";
import { Btn, Dot, Label, Link, T } from "../shell/kit";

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

function Device({ f, animate }: { f: FlowModel; animate: boolean }) {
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
        <text {...T.caption}>{f.opened ? "Waiting for you to approve on GitHub…" : "The code works for 15 minutes."}</text>
      </row>
      <row gap={10} align="center">
        <Btn k="flow-simulate" help="Prototype only: stands in for approving on github.com" onPress={() => dispatch({ type: "identityApprove" })}>Simulate approve</Btn>
        <Btn k="flow-cancel" kind="ghost" onPress={() => dispatch({ type: "identityCancel" })}>Cancel</Btn>
      </row>
    </col>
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
        <row w="full" gap={8} align="center">
          <Label>Accounts</Label>
          <box grow={1} />
          <Btn k="connect-github" kind="primary" onPress={() => dispatch({ type: "identityConnect", bot: false })}>Connect GitHub</Btn>
          <Btn k="connect-bot" onPress={() => dispatch({ type: "identityConnect", bot: true })}>Connect a bot login</Btn>
          <Btn k="add-token" kind="ghost" onPress={() => dispatch({ type: "identityAddToken" })}>Add a token</Btn>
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
        {m.flow !== undefined && <Device f={m.flow} animate={m.animate} />}
        <col w="full" radius={10} fill="surface" border="border" borderWidth={1}>{rows}</col>
        <row w="full" gap={10} align="center">
          <Btn k="break" kind="ghost" help="Prototype only: ends the first login that refreshes itself" onPress={() => dispatch({ type: "identityBreak" })}>Simulate a login ending</Btn>
        </row>
        <text {...T.caption} color="text-tertiary" wrap>A login that no box uses for six months signs out. Pasted tokens never refresh: replace them before they end.</text>
      </col>
    </col>
  );
}
