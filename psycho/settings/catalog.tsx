// Settings ▸ Harnesses and Credentials: the selected computer's catalog. The search field is a
// Rust text input (`slot`); the computer menu, the harness window and the credential sheet stay
// Rust, and deleting or rotating is confirmed there.
import { sendSettings } from "../send";
import type { Child } from "@rune/ui";
import type { CatalogPage, CredentialMode, SettingsModel } from "../model";
import { Line } from "../kit/form";
import { github } from "./github";
import { CAPTION } from "../kit/text";
import { Button } from "../kit/buttons";
import { Section } from "../kit/cards";
import { Note } from "../kit/notes";

const CREDENTIAL_ACTIONS: [CredentialMode, string][] = [
  ["rotate", "Rotate token…"],
  ["details", "Details…"],
  ["delete", "Delete…"],
];

function rows(m: SettingsModel, c: CatalogPage): Child[] {
  if (m.page === "harnesses") {
    return c.harnesses.map((h) => (
      <Line label={h.name} caption={h.status}
        control={
          <row gap={8} align="center">
            {h.isDefault ? (
              <text {...CAPTION}>Default</text>
            ) : (
              <Button key={`default-${h.id}`} title="Make Default" disabled={c.busy || !h.canDefault}
                onPress={() => sendSettings.catalog({ op: "makeDefaultHarness", id: h.id })} />
            )}
            <Button key={`manage-${h.id}`} title="Manage…" onPress={() => sendSettings.catalog({ op: "manageHarness", id: h.id })} />
          </row>
        } />
    ));
  }
  return c.credentials.map((cred) => (
    <Line label={cred.name} caption={cred.detail}
      control={
        <row gap={6} align="center">
          {CREDENTIAL_ACTIONS.filter(([mode]) => mode !== "rotate" || cred.rotatable).map(([mode, title]) => (
            <Button key={title} title={title} disabled={c.busy}
              onPress={() => sendSettings.catalog({ op: "openCredential", id: cred.id, mode })} />
          ))}
        </row>
      } />
  ));
}

export function catalog(m: SettingsModel): Child[] {
  const c = m.catalog!;
  const harnesses = m.page === "harnesses";
  const content: Child[] = [
    <row>
      <Button variant="menu" key="catalog-computer" title={c.computer} onPress={() => sendSettings.catalog({ op: "computerMenu" })} />
    </row>,
    <text size={12} color="text-secondary">
      {harnesses
        ? "Shared logins, settings and launch defaults on the selected computer."
        : "Stored credentials on the selected computer."}
    </text>,
  ];
  if (!c.connected) {
    content.push(<Section variant="grouped" title="Connect to Discobox" rows={[<Note variant="form">{"Choose a server in Connection settings."}</Note>]} />);
    return content;
  }
  if (c.github !== undefined) {
    content.push(...github(c.github, c));
    content.push(<text size={13} weight={600} color="text" pt={6}>Other credentials</text>);
  }
  content.push(
    harnesses ? (
      <text {...CAPTION} wrap w="full">
        The default is shared with other Discobox clients on this computer and project. New tasks preselect it; existing tasks keep their harness.
      </text>
    ) : (
      <slot name="credential-search" />
    ),
  );
  if (c.error !== undefined) content.push(<text {...CAPTION} color="danger">{c.error}</text>);
  const list = c.empty !== undefined ? [<Note variant="form">{c.empty}</Note>] : rows(m, c);
  if (list.length > 0) content.push(<Section variant="grouped" rows={list} />);
  content.push(
    <row w="full">
      <box grow={1} />
      <Button key="refresh-catalog" title="Refresh" disabled={c.busy} onPress={() => sendSettings.catalog({ op: "refresh" })} />
    </row>,
  );
  return content;
}
