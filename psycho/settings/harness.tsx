// The harness window's body, from src/ui/psycho/harness.rs: a harness's saved login and
// configuration, saving changes from a running box, and the review of those changes. The title,
// subtitle and footer (Save changes, Discard changes, Check again, Refresh saved state, Done) stay
// Rust (src/ui/settings/harness.rs). Copy is verbatim from the Rust view this replaced.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type {
  ConfigFile, Diff, FileChange, FileFlag, FileGroupKind, HarnessDetails, HarnessModel, HarnessReview, LoginChange,
  LoginKind, Receipt, SavedLogin,
} from "../model";
import { CALLOUT, CALLOUT_SECONDARY, CAPTION, Label, MONO_CAPTION } from "../kit/text";
import { Button } from "../kit/buttons";

function Note({ text }: { text: string }) {
  return <text {...CALLOUT_SECONDARY} wrap>{text}</text>;
}

function Warning({ text }: { text: string }) {
  return <text {...CALLOUT} color="warning" wrap selectable>{text}</text>;
}

function Card({ title, children }: { title: string; children?: Child }) {
  return (
    <col w="full" gap={8} pad={12} radius={6} fill="chrome" border="border" borderWidth={1}>
      <Label variant="wrapped">{title}</Label>
      {children}
    </col>
  );
}

/** A button that shows its section's detail beneath it while expanded. */
function Disclose(p: { name: string; title: string; expanded: boolean; children?: Child }) {
  return (
    <col gap={6}>
      <Button key={p.name} title={p.title} onPress={() => dispatch({ type: "toggleHarnessSection", key: p.name })} />
      {p.expanded && p.children}
    </col>
  );
}

function Toggle(p: { name: string; title: string; on: boolean; disabled: boolean; onPress: () => void }) {
  return (
    <semantics checked={p.on}>
      <row gap={8} align="center" role="checkbox" label={p.title} focusable disabled={p.disabled} onPress={p.onPress}>
        <switch name={p.name} on={p.on} enabled={!p.disabled} label={p.title} focusable={false} />
        <Label variant="wrapped">{p.title}</Label>
      </row>
    </semantics>
  );
}

function Code({ text }: { text: string }) {
  return (
    <col w="full" maxH={150} scrollY fill="canvas" radius={5} pad={8}>
      <text {...MONO_CAPTION} wrap selectable>{text}</text>
    </col>
  );
}

// ---- Overview -----------------------------------------------------------------------------------

const RECEIPTS: Record<Receipt, (m: HarnessModel) => [string, string]> = {
  saved: (m) => ["Login and configuration saved", `These changes are saved on ${m.computer} for boxes using this harness.`],
  discarded: () => ["Unsaved changes discarded", "The shared harness configuration and the box’s local files were left unchanged."],
  savedHandoffPending: () => ["Saved · finishing the box update", "The shared settings and login are saved. The source box is still being updated; you do not need to sign in again for this save."],
  savedHandoffSuperseded: () => ["Saved · newer changes are in use", "The changes were saved, but a newer change now takes precedence for the source box. Refresh saved state to see what applies."],
  unknown: () => ["Check the save result", "The server returned a result this app does not recognize. Refresh saved state and review again before retrying."],
};

const LOGINS: Record<LoginKind, [string, string]> = {
  refreshableOauth: ["Login saved · Refreshable OAuth", "Refresh credentials are stored on the server. The provider may still require you to sign in again."],
  oauth: ["Login saved · Renewal not confirmed", "The server does not report a refreshable login. Sign in inside a box, then review and save the login to share it with new boxes."],
  credential: ["Credential saved", "This credential follows its issuer’s expiry policy."],
};

const GROUPS: Record<FileGroupKind, string> = {
  configuredFiles: "Saved files",
  fileOverrides: "Personal overrides",
  files: "Bundle defaults",
};

function Login({ login }: { login: SavedLogin }) {
  const [status, description] = LOGINS[login.kind];
  const access = login.expiresAt === undefined ? "No binding expiry" : `Expires ${login.expiresAt}`;
  return (
    <Disclose name={login.key} title={login.name ?? "Saved credential"} expanded={login.expanded}>
      <col gap={5}>
        <Note text={status} />
        <Note text={`Environment variable · ${login.envVar}`} />
        <Note text={`Shared access · ${access}`} />
        <Note text={description} />
      </col>
    </Disclose>
  );
}

function File({ file }: { file: ConfigFile }) {
  return (
    <Disclose name={file.key} title={file.path ?? "File"} expanded={file.content !== undefined}>
      <Code text={file.content ?? ""} />
    </Disclose>
  );
}

function details(m: HarnessModel, d: HarnessDetails): Child[] {
  const logins: Child[] = d.logins.length === 0
    ? [
      <Label variant="wrapped">No shared login saved</Label>,
      <Note text="Sign in inside a box, then save its login here for other boxes using this harness." />,
    ]
    : d.logins.map((login) => <Login login={login} />);
  if (d.notice !== undefined) logins.push(<Note text={d.notice} />);
  const files: Child[] = [];
  for (const g of d.groups) {
    files.push(<Note text={`${GROUPS[g.group]} · ${g.files.length === 0 ? "None" : g.files.length}`} />);
    files.push(...g.files.map((file) => <File file={file} />));
  }
  if (d.bundle !== undefined) files.push(<Note text={`Software bundle · ${d.bundle}`} />);
  if (d.extends !== undefined) files.push(<Note text={`Based on · ${d.extends}`} />);
  if (d.image !== undefined) files.push(<Note text={`Image · ${d.image}`} />);
  return [
    <Card title="Saved login">{logins}</Card>,
    <Card title="Configuration">{files}</Card>,
    <Card title="New box defaults">
      <Toggle name="manager-default" title="Enable Discobox API access" on={d.managerDefault}
        disabled={m.blocked || m.legacy} onPress={() => dispatch({ type: "toggleHarnessManagerDefault" })} />
      <Note text={m.legacy
        ? "Update this host’s Discobox server to enable manager access at launch."
        : "New boxes can act as managers: discover boxes, create children and manage boxes they lead, within Discobox’s permissions. This grants no credential access."} />
      <Note text="Default in this app for this computer, project and harness. You can override it in New Box. Changing it does not change existing boxes or another account variant." />
    </Card>,
    d.showMakeDefault && (
      <Button key="harness-make-default" title="Make Default" disabled={!d.makeDefaultEnabled}
        onPress={() => dispatch({ type: "makeHarnessDefault" })} />
    ),
  ];
}

function overview(m: HarnessModel): Child[] {
  const ready = !m.blocked && m.source !== undefined;
  const out: Child[] = [];
  if (m.receipt !== undefined) {
    const [title, message] = RECEIPTS[m.receipt](m);
    out.push(
      <Card title={title}>
        <Note text={message} />
        {m.receipt === "savedHandoffPending" && (
          <Button key="harness-check-update" title="Check box update" disabled={m.blocked}
            onPress={() => dispatch({ type: "reviewHarness" })} />
        )}
      </Card>,
    );
  }
  if (m.details !== undefined) out.push(...details(m, m.details));
  out.push(
    <Card title="Save changes from a box">
      {m.hasSources ? (
        <row gap={8} align="center">
          <Button key="harness-source" title={m.source ?? "Choose a running box…"} disabled={m.blocked}
            onPress={() => dispatch({ type: "harnessSourceMenu" })} />
          <Button key="harness-open-box" title="Open box" disabled={!ready}
            onPress={() => dispatch({ type: "openHarnessSource" })} />
          <box grow={1} />
          <Button key="harness-review" title="Review changes" variant="prominent" disabled={!ready || m.legacy}
            onPress={() => dispatch({ type: "reviewHarness" })} />
        </row>
      ) : (
        <Note text={m.busy ? "Loading running boxes…" : "Start a box with this harness to sign in or change its settings."} />
      )}
      {m.demo && (
        <Button key="harness-new-box" title="New box to sign in…" disabled={m.blocked || m.legacy}
          onPress={() => dispatch({ type: "newBoxForHarness" })} />
      )}
    </Card>,
  );
  return out;
}

// ---- Review -------------------------------------------------------------------------------------

const FLAGS: Record<FileFlag, string> = {
  removed: "Removed",
  restoresBaseline: "Restores baseline",
  added: "Added",
  modified: "Modified",
};

function plural(count: number, title: string): string {
  return `${count} ${title}${count === 1 ? "" : "s"}`;
}

function heading(r: HarnessReview): string {
  if (r.state === "saved-handoff-pending") return "Saved · source box update pending";
  const parts: string[] = [];
  if (r.logins.length > 0) parts.push(plural(r.logins.length, "credential update"));
  if (r.files.length > 0) parts.push(plural(r.files.length, "file change"));
  return parts.length === 0 ? "Review changes" : parts.join(" · ");
}

function explanation(r: HarnessReview): string | undefined {
  switch (r.state) {
    case "saved-handoff-pending":
      return "The shared login and settings are saved. The source box still needs its update; you do not need to sign in again.";
    case "initializing":
      return "The harness is preparing its saved-settings baseline. Check again shortly.";
    case "unavailable":
      return "The box cannot report its harness changes right now. Local changes have not been saved or discarded.";
    case "unsupported":
      return "This harness does not support saving login or settings from a box. Its local changes remain in the box.";
    case "pending":
      return r.canSave ? undefined : "These changes already match the shared harness settings. There is nothing new to save.";
    case "clean":
    case "none":
    case "saved":
    case "discarded":
    case "idle":
      return "There are no changes to share. Sign in or edit settings inside this box, then check again.";
    default:
      return undefined;
  }
}

function LoginRows({ login }: { login: LoginChange }) {
  const summary = [login.provider, login.kind === "oauth" ? "Refreshable OAuth" : login.kind, login.envName, login.expiresAt]
    .filter((part) => part !== undefined)
    .join(" · ");
  return [
    <Label variant="wrapped">{login.account ?? "Shared login"}</Label>,
    summary !== "" && <Note text={summary} />,
    <Note text={login.replaces.length === 0
      ? "No existing shared login reported for this variable."
      : `Replaces shared login: ${login.replaces.join(", ")}`} />,
  ];
}

function Comparison({ diff }: { diff: Diff }) {
  if (diff.diff === "whole") {
    return (
      <col gap={6}>
        <Note text="Large file · full versions shown to keep review responsive." />
        <Note text="Current" />
        <Code text={diff.before} />
        <Note text="Proposed" />
        <Code text={diff.after} />
      </col>
    );
  }
  const PREFIX = { same: "  ", removed: "− ", added: "+ " } as const;
  const INK = { same: "text-secondary", removed: "danger", added: "success" } as const;
  return (
    <col w="full" maxH={180} scrollY pad={8} radius={5} fill="canvas">
      <col w="full" gap={3}>
        <row gap={12}>
          <text {...CAPTION} color="danger">− Removed</text>
          <text {...CAPTION} color="success">+ Added</text>
        </row>
        {diff.lines.map((line) => (
          <text {...MONO_CAPTION} color={INK[line.change]} wrap selectable>{`${PREFIX[line.change]}${line.text}`}</text>
        ))}
      </col>
    </col>
  );
}

function FileRows({ file }: { file: FileChange }) {
  const versions: Child[] = [];
  if (file.shadowed) versions.push(<Note text="A personal override stays active above this saved file." />);
  if (file.delivery !== undefined) {
    const { createOnly, previous } = file.delivery;
    versions.push(<Note text={`File delivery · ${createOnly ? "Create only when missing" : "May replace an existing file"}`} />);
    if (previous !== undefined) {
      versions.push(<Note text={`Previously: ${previous ? "create only when missing" : "may replace an existing file"}`} />);
    }
  }
  if (file.diff !== undefined) versions.push(<Comparison diff={file.diff} />);
  return (
    <Disclose name={file.key} title={`${file.path ?? "File"} · ${FLAGS[file.flag]}`} expanded={file.expanded}>
      <col gap={6}>{versions}</col>
    </Disclose>
  );
}

function review(m: HarnessModel, r: HarnessReview): Child[] {
  const out: Child[] = [
    <Label variant="wrapped">{heading(r)}</Label>,
    <Note text={`Save for ${m.name} · ${m.computer} · project ${m.project}.`} />,
    <Note text="This updates the shared login and settings for this harness on this server. Other computers and account variants are separate. New boxes receive the saved settings; existing boxes keep their local settings. Replacing a shared login affects boxes already using that credential. Settings may include hooks and commands." />,
    <Button key="harness-open-source" title="Open source box" disabled={m.blocked}
      onPress={() => dispatch({ type: "openHarnessSource" })} />,
  ];
  const message = explanation(r);
  if (message !== undefined) {
    out.push(<Note text={message} />);
    if (r.state === "saved-handoff-pending") {
      out.push(<Note text="Your changes are saved. You can retry updating the source box without signing in again." />);
    }
  } else if (!r.canSave && !r.canDiscard) {
    out.push(
      <Label variant="wrapped">No changes to save</Label>,
      <Note text="After signing in or changing settings, wait briefly and check again." />,
    );
  }
  if (r.logins.length > 0) {
    out.push(<Card title="Login and credentials">{r.logins.map((login) => LoginRows({ login }))}</Card>);
  }
  if (r.files.length > 0) {
    out.push(<Card title="Configuration changes">{r.files.map((file) => <FileRows file={file} />)}</Card>);
  }
  out.push(...r.diagnostics.map((message) => <Warning text={message} />));
  if (r.canSave) {
    out.push(
      <Toggle name="reviewed-harness"
        title={r.state === "saved-handoff-pending"
          ? "Retry updating the source box with the saved changes"
          : "Share these login and configuration changes"}
        on={r.reviewed} disabled={m.blocked} onPress={() => dispatch({ type: "toggleHarnessReviewed" })} />,
    );
  }
  return out;
}

// ---- The body -----------------------------------------------------------------------------------

function trailer(m: HarnessModel): Child {
  if (m.error !== undefined) return <Warning text={m.error} />;
  if (m.stale) return <Note text="This computer disconnected or reconnected. Reopen harness management to continue." />;
  return null;
}

export function harnessBody(_view: unknown, m: HarnessModel) {
  if (m.page === "discard") {
    return (
      <col>
        <Note text={`Discard the reviewed changes from “${m.source ?? "Selected box"}”? This does not change the shared harness configuration or the box’s local files.`} />
        {trailer(m)}
      </col>
    );
  }
  const body = m.page === "review" && m.review !== undefined ? review(m, m.review) : overview(m);
  return (
    <col w="full" gap={12}>
      {body}
      {trailer(m)}
    </col>
  );
}
