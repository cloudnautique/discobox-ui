// The body of the credential sheet (Settings ▸ Credentials): details, the route editor, the save
// review, rotation and deletion. The title and every footer button stay Rust
// (src/ui/settings/credentials.rs), and so do the text fields, the token's among them (`slot`).
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { CredentialModel } from "../model";
import { CALLOUT, CALLOUT_SECONDARY, HEADLINE, Label, MONO_CAPTION } from "../kit/text";
import { Button } from "../kit/buttons";

const NO_DESTINATIONS = "No allowed destinations";

function Note({ text }: { text: string }) {
  return <text {...CALLOUT_SECONDARY} wrap w="full">{text}</text>;
}

function details(e: CredentialModel): Child[] {
  if (!e.loaded) return [];
  const out: Child[] = [<Note text={`Shared project credential · ${e.kind}`} />];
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
          onPress={() => dispatch({ type: "editCredentialRoutes" })} />
      </row>,
      <Note text="These routes limit every box using this credential. Each box’s own grant and any parent restrictions also apply." />,
      <wrapAnywhere font="mono-caption" color="text-secondary" selectable>{routes}</wrapAnywhere>,
    );
  }
  if (e.hasLimit) {
    out.push(
      <Label variant="field">Maximum grant lifetime</Label>,
      <slot name="credential-limit" />,
      <Note text="This limit applies to new grants. Existing grants keep their expiry. Zero permits a grant without expiry." />,
    );
    if (e.limitError !== undefined) out.push(<Note text={e.limitError} />);
  } else {
    out.push(<Note text="This server does not report editable lifetime limits." />);
  }
  return out;
}

function editRoutes(e: CredentialModel): Child[] {
  return [
    <Note text="Enter one Discobox route per line. Each box’s grant can narrow these routes further." />,
    <text {...MONO_CAPTION} color="text-secondary">POST api.example.test/projects/demo/issues/*/comments</text>,
    <slot name="credential-route-draft" />,
    e.draftEmpty && <Note text="With no routes, this credential cannot be sent to any destination." />,
  ];
}

function review(e: CredentialModel): Child[] {
  const out: Child[] = [];
  if (e.lifetime !== undefined) {
    out.push(
      <Label variant="field">Maximum grant lifetime</Label>,
      <Note text={`${e.lifetime.from} → ${e.lifetime.to}`} />,
      <Note text="Existing grants keep their expiry." />,
    );
  }
  if (e.host !== undefined) {
    out.push(<Label variant="field">Allowed host</Label>, <Note text={`${e.host.from || "Any host"} → ${e.host.to || "Any host"}`} />);
  }
  if (e.sharedRoutes !== undefined) {
    const { from, to } = e.sharedRoutes;
    out.push(
      <Label variant="field">Shared routes</Label>,
      <Note text={`Previous\n${from || NO_DESTINATIONS}\n\nNew\n${to || NO_DESTINATIONS}`} />,
      <Note text={to === ""
        ? "This credential will have no allowed destinations."
        : "These routes apply to every box using this credential."} />,
    );
  }
  return out;
}

function rotate(e: CredentialModel): Child[] {
  const toggle = () => dispatch({ type: "toggleCredentialExpiry" });
  return [
    <Note text="Paste the new token from your provider. Boxes using this shared credential will use the replacement with their existing grants." />,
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
  rotated: () => [<Note text="Discobox saved the replacement token." />],
  delete: (e: CredentialModel) => [
    <Note text={`Delete ${e.name} from this server? Access depending on it may stop working. This cannot be undone.`} />,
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
