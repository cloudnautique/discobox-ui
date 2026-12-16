// The body of the credential sheet (Settings ▸ Credentials): details, the route editor, the save
// review, rotation and deletion. The title and every footer button stay Rust
// (src/ui/settings/credentials.rs), and so do the text fields, the token's among them (`slot`).
import { sendSettings } from "../send";
import type { Child } from "@rune/ui";
import type { CredentialModel } from "../model";
import { CALLOUT, HEADLINE, Label, MONO_CAPTION } from "../kit/text";
import { Button } from "../kit/buttons";
import { Note } from "../kit/notes";

const NO_DESTINATIONS = "No allowed destinations";

function details(e: CredentialModel): Child[] {
  if (!e.loaded) return [];
  const out: Child[] = [<Note fullWidth>{`Shared project credential · ${e.kind}`}</Note>];
  if (e.legacy) {
    out.push(<Label variant="field">Allowed host</Label>, <slot name="credential-host" />);
  } else {
    const routes = e.routes === undefined
      ? "This credential uses route fields this client cannot edit."
      : e.routes === "" ? NO_DESTINATIONS : e.routes;
    out.push(
      <row align="center">
        <Label variant="field">Shared credential routes</Label>
        <box grow={1} />
        <Button key="credential-edit-routes" title="Edit routes…" disabled={e.routes === undefined || e.busy}
          onPress={() => sendSettings.catalog({ op: "editRoutes" })} />
      </row>,
      <Note fullWidth>{"These routes limit every manager and task using this credential. Each one’s own grant and any parent restrictions also apply."}</Note>,
      <wrapAnywhere font="mono-caption" color="text-secondary" selectable>{routes}</wrapAnywhere>,
    );
  }
  if (e.hasLimit) {
    out.push(
      <Label variant="field">Maximum grant lifetime</Label>,
      <slot name="credential-limit" />,
      <Note fullWidth>{"This limit applies to new grants. Existing grants keep their expiry. Zero permits a grant without expiry."}</Note>,
    );
    if (e.limitError !== undefined) out.push(<Note fullWidth>{e.limitError}</Note>);
  } else {
    out.push(<Note fullWidth>{"This server does not report editable lifetime limits."}</Note>);
  }
  return out;
}

function editRoutes(e: CredentialModel): Child[] {
  return [
    <Note fullWidth>{"Enter one Discobox route per line. Each one’s grant can narrow these routes further."}</Note>,
    <text {...MONO_CAPTION} color="text-secondary">POST api.example.test/projects/demo/issues/*/comments</text>,
    <slot name="credential-route-draft" />,
    e.draftEmpty && <Note fullWidth>{"With no routes, this credential cannot be sent to any destination."}</Note>,
  ];
}

function review(e: CredentialModel): Child[] {
  const out: Child[] = [];
  if (e.lifetime !== undefined) {
    out.push(
      <Label variant="field">Maximum grant lifetime</Label>,
      <Note fullWidth>{`${e.lifetime.from} → ${e.lifetime.to}`}</Note>,
      <Note fullWidth>{"Existing grants keep their expiry."}</Note>,
    );
  }
  if (e.host !== undefined) {
    out.push(<Label variant="field">Allowed host</Label>, <Note fullWidth>{`${e.host.from || "Any host"} → ${e.host.to || "Any host"}`}</Note>);
  }
  if (e.sharedRoutes !== undefined) {
    const { from, to } = e.sharedRoutes;
    out.push(
      <Label variant="field">Shared routes</Label>,
      <Note fullWidth>{`Previous\n${from || NO_DESTINATIONS}\n\nNew\n${to || NO_DESTINATIONS}`}</Note>,
      <Note fullWidth>{to === ""
        ? "This credential will have no allowed destinations."
        : "These routes apply to every manager and task using this credential."}</Note>,
    );
  }
  return out;
}

function rotate(e: CredentialModel): Child[] {
  const toggle = () => sendSettings.catalog({ op: "toggleExpiry" });
  return [
    <Note fullWidth>{"Paste the new token from your provider. Tasks using this shared credential will use the replacement with their existing grants."}</Note>,
    <slot name="credential-token" />,
    <semantics checked={e.expires}>
      <row gap={8} align="center" role="checkbox" label="Record the new token’s expiry" focusable onPress={toggle}>
        <switch name="credential-expiry-toggle" on={e.expires} enabled={!e.busy} label="Record token expiry"
          focusable={false} />
        <text {...CALLOUT}>Record the new token’s expiry</text>
      </row>
    </semantics>,
    e.expires && [<Label variant="field">Expires</Label>, <slot name="credential-expiry" />],
  ];
}

const STEPS = {
  details,
  editRoutes,
  reviewLimits: review,
  rotate,
  rotated: () => [<Note fullWidth>{"Discobox saved the replacement token."}</Note>],
  delete: (e: CredentialModel) => [
    <Note fullWidth>{`Delete ${e.name} from this server? Access depending on it may stop working. This cannot be undone.`}</Note>,
  ],
};

export function credential(e: CredentialModel) {
  return (
    <col gap={12}>
      <text {...HEADLINE}>{e.name}</text>
      {STEPS[e.step](e)}
      {e.error !== undefined && <wrapAnywhere font="callout" color="danger" selectable>{e.error}</wrapAnywhere>}
      {e.busy && <spinner size={16} />}
    </col>
  );
}
