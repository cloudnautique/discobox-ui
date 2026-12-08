// The New box sheet: the destination, repository, starting prompt, manager access, box secrets,
// and the footer's health, error and reason Create is unavailable. Rust keeps the draft and what
// blocks Create (src/ui/psycho/new_box.rs), the modal frame, the text fields and the Create button
// (the sheet's default button); the script places those by name (`slot`). The five menus are Rust
// popups that `newBoxMenu` opens. Copy is verbatim from the Rust view this replaced.
import { dispatch } from "@app";
import type { Child, IconName } from "@rune/ui";
import type { NewBoxModel, NewBoxPicker } from "../model";
import { Button, CALLOUT, CALLOUT_MEDIUM, CAPTION, Hairline, MenuButton } from "../widgets";

const CACHE_NOTE =
  "Cache free space is unavailable. A separate cache disk can fill up while the data disk has space.";

function Caption({ children }: { children: string }) {
  return <text {...CAPTION} wrap>{children}</text>;
}

function Warning({ children }: { children: string }) {
  return <text {...CALLOUT} color="warning" wrap>{children}</text>;
}

function Section({ children }: { children: string }) {
  return <text {...CAPTION} weight="semibold">{children}</text>;
}

/** A menu button that opens one of Rust's popups, dimmed while it can't be pressed. */
function Picker(p: { name: string; picker: NewBoxPicker; title: string; disabled: boolean }) {
  return (
    <MenuButton key={p.name} title={p.title} disabled={p.disabled} opacity={p.disabled ? 0.5 : 1}
      onPress={() => dispatch({ type: "newBoxMenu", picker: p.picker })} />
  );
}

function Destination(p: { label: string; glyph: IconName; control: Child }) {
  return (
    <row h={43} w="full" px={12} gap={10} align="center">
      <icon size={15} color="text-secondary">{p.glyph}</icon>
      <text {...CALLOUT_MEDIUM}>{p.label}</text>
      <box grow={1} />
      {p.control}
    </row>
  );
}

function Divider() {
  return <box h={1} fill="border" ml={38} />;
}

function Destinations({ m }: { m: NewBoxModel }) {
  return (
    <col gap={8}>
      <Section>DESTINATION & AGENT</Section>
      <col radius={8} fill="chrome" border="border" borderWidth={1}>
        <Destination label="Computer" glyph="monitor"
          control={<Picker name="new-box-computer" picker="computer" title={m.computer.title} disabled={m.computer.disabled} />} />
        <Divider />
        <Destination label="Pool" glyph="layers"
          control={<Picker name="new-box-pool" picker="pool" title={m.pool.title} disabled={m.pool.disabled} />} />
        <Divider />
        <Destination label="Harness" glyph="terminal"
          control={<Picker name="new-box-harness" picker="harness" title={m.harness.title} disabled={m.harness.disabled} />} />
      </col>
    </col>
  );
}

function Repository({ m }: { m: NewBoxModel }) {
  return (
    <col gap={8}>
      <Section>Repository</Section>
      <row align="center" gap={8}>
        <slot name="repository" />
        <Picker name="new-box-repositories" picker="repositories" title="Recent repositories"
          disabled={m.repositoriesDisabled} />
      </row>
    </col>
  );
}

function StartingPrompt({ m }: { m: NewBoxModel }) {
  return (
    <col gap={8}>
      <Section>Starting prompt</Section>
      <col w="full" role="textbox" pad={10} fill="canvas" radius={8} border={m.promptFocused ? "accent" : "border"}
        borderWidth={1}>
        <slot name="prompt" />
      </col>
    </col>
  );
}

function ManagerAccess({ m }: { m: NewBoxModel }) {
  const g = m.manager;
  return (
    <col gap={8} pad={12} radius={8} fill="chrome" border="border" borderWidth={1}>
      <Section>MANAGER ACCESS</Section>
      <row align="center" gap={8}>
        <text {...CALLOUT_MEDIUM}>Discobox API access</text>
        <box grow={1} />
        <Picker name="new-box-manager" picker="manager" title={g.menu.title} disabled={g.menu.disabled} />
      </row>
      <Caption>{g.legacy
        ? "This host uses the legacy harness API. Update Discobox to enable API access at launch."
        : "API access lets this box act as a manager: discover boxes, create children and manage boxes it leads, within Discobox’s permissions. It grants no credential access."}</Caption>
      {g.enabled && <Warning>Creating this box also enables its Discobox API access on the selected computer.</Warning>}
    </col>
  );
}

function SecretCard({ id, creating }: { id: number; creating: boolean }) {
  return (
    <col gap={8} pad={12} radius={8} fill="canvas" border="border" borderWidth={1}>
      <row align="center">
        <Section>Box secret</Section>
        <box grow={1} />
        <Button key={`new-box-remove-secret-${id}`} title="Remove secret" disabled={creating}
          onPress={() => dispatch({ type: "removeNewBoxSecret", id })} />
      </row>
      <col gap={4}><Section>Environment variable</Section><slot name={`environment-${id}`} /></col>
      <col gap={4}><Section>Allowed host</Section><slot name={`host-${id}`} /></col>
      <col gap={4}><Section>Secret value</Section><slot name={`token-${id}`} /></col>
    </col>
  );
}

function Secrets({ m }: { m: NewBoxModel }) {
  const s = m.secrets;
  const count = s.ids.length === 0 ? "Optional" : String(s.ids.length);
  return (
    <col gap={10} pad={12} radius={8} fill="chrome" border="border" borderWidth={1}>
      <row align="center" gap={8}>
        <Button key="new-box-secrets" title="Box secrets" disabled={m.creating}
          onPress={() => dispatch({ type: "toggleNewBoxSecrets" })} />
        <box grow={1} />
        <Caption>{count}</Caption>
      </row>
      {s.open && [
        <Caption>API keys and MCP tokens used by this box. Agent sign-in is managed separately in Settings → Harnesses.</Caption>,
        s.ids.map((id) => <SecretCard id={id} creating={m.creating} />),
        s.canAdd && (
          <row>
            <Button key="new-box-add-secret" title={s.ids.length === 0 ? "Add secret" : "Add another secret"}
              disabled={m.creating} onPress={() => dispatch({ type: "addNewBoxSecret" })} />
          </row>
        ),
        <Caption>{"Use ${VARIABLE} in your MCP headers. Discobox supplies a placeholder and inserts the token for requests to its destination host. Older servers may ask you to approve its first use."}</Caption>,
        s.ids.length > 0 && <Caption>Token drafts are cleared when you change computers or close this window.</Caption>,
      ]}
    </col>
  );
}

function Resources({ m }: { m: NewBoxModel }) {
  const r = m.resources;
  return (
    <col gap={8}>
      <row gap={8} align="center">
        {r.messages.length === 0 ? <Caption>{r.title}</Caption> : <Warning>{r.title}</Warning>}
        <box grow={1} />
        <Button key="new-box-resources" title={r.open ? "Hide Details" : "Details"} disabled={m.creating}
          onPress={() => dispatch({ type: "toggleNewBoxResources" })} />
      </row>
      {r.messages.map((message) => <Warning>{message}</Warning>)}
      {r.poolError !== undefined && <Caption>{r.poolError}</Caption>}
      {r.open && [
        r.readings !== undefined &&
          <Caption>{`Memory available ${r.readings.memory} · CPU ${r.readings.cpu} of ${r.readings.cpuCapacity}`}</Caption>,
        <Caption>{CACHE_NOTE}</Caption>,
        <Button key="new-box-manage-resources" title="Manage Resources…" disabled={r.manageDisabled}
          onPress={() => dispatch({ type: "manageNewBoxResources" })} />,
      ]}
    </col>
  );
}

// The form's height follows the window's: what the footer's summary adds above its usual size
// takes from the form, which scrolls inside.
function formHeight(m: NewBoxModel): number {
  let extra = 22 * m.resources.messages.length + (m.resources.open ? 68 : 0);
  if (m.error !== undefined) extra += 48;
  if (m.status !== undefined) extra += 44;
  return Math.min(Math.max(m.windowHeight - 196 - extra, 180), 580);
}

export function newBox(_view: unknown, m: NewBoxModel) {
  return (
    <col>
      <row pad={24} gap={12} align="center">
        <row w={36} h={36} center radius={10} fill="selection">
          <icon size={18} color="accent">{"package" as const}</icon>
        </row>
        <col gap={4}>
          <text size={15} weight="semibold" color="text">New box</text>
          <Caption>Create a workspace for your agent.</Caption>
        </col>
        <box grow={1} />
        {m.shortcut !== undefined && (
          <row h={18} px={5} center radius={4} fill="canvas" border="border" borderWidth={1}>
            <text {...CAPTION}>{m.shortcut}</text>
          </row>
        )}
      </row>
      <Hairline />
      <col w="full" h={formHeight(m)} scrollY>
        <col w="full" pad={24} gap={18}>
          <Destinations m={m} />
          <Repository m={m} />
          <StartingPrompt m={m} />
          <ManagerAccess m={m} />
          <Secrets m={m} />
        </col>
      </col>
      <Hairline />
      <col gap={12} px={24} py={16} fill="chrome">
        <Resources m={m} />
        {m.error !== undefined && <Warning>{m.error}</Warning>}
        {m.status !== undefined && (m.status.busy
          ? <row gap={8} align="center"><spinner size={14} /><Caption>{m.status.reason}</Caption></row>
          : <Caption>{m.status.reason}</Caption>)}
        <row align="center" gap={12}>
          <Button key="new-box-cancel" title="Cancel" disabled={m.creating}
            onPress={() => dispatch({ type: "closeNewBox" })} />
          <box grow={1} />
          <slot name="create" />
        </row>
      </col>
    </col>
  );
}
