// The Harnesses page of the new shell (docs/design/new-shell/SPEC.md §6), from
// src/ui/psycho/harnesses.rs. A card per harness: how it stands, the one new managers run, and
// the check's four steps. Signing in is harness management's (Set up, Sign out). Copy is verbatim
// from the prototype's usage.tsx.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { HarnessCard, HarnessTab, HarnessesPageModel, LimitCard, LimitWindow, NoUsage, UsagePageModel } from "../model";
import { Heading, T } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { Card } from "../kit/cards";
import { Dot, Pill } from "../kit/indicators";
import { Avatar } from "../kit/avatar";
import { CheckRow, UsageMeter } from "../kit/rows";

const INTRO = "Every manager and task runs a harness: the coding agent that works in it. Here is each one Discobox has, how it signs in, and which one new managers run. Signing one in sets it up for every manager and task that runs it.";
const CHECK_HELP = "The check starts a short-lived task on this harness, asks it to say hello, then removes the task. A pass means the harness started, signed in and answered; a failure names the step that failed and why.";
const USAGE_INTRO = "Each harness’s limits and when they reset. Each harness runs on its own plan; Discobox doesn’t bill for it.";
const WHERE = "Limits and resets: the latest quota reading the proxy recorded, from a Claude or ChatGPT sign-in. Discobox doesn’t keep the history yet, and no harness reports dollars or tokens.";
const DEFAULT_HELP = "The default can’t be signed out. Make another harness the default first.";

/** One harness. Every card is the same size, so a row of them is even whatever each one holds: how it
 * stands and what it can do. The check's results are below the row, full width, never inside. */
function HarnessOverview({ c }: { c: HarnessCard }) {
  const key = (name: string) => `harness-${name}-${c.host}-${c.id}`;
  return (
    <Card variant="harness" key={`harness-card-${c.host}-${c.id}`} selected={c.isDefault}>
      <row w="full" gap={12} align="center">
        <Avatar agent={c.agent} name={c.name} size={28} />
        <col grow={1} minW={0} gap={2}>
          <row gap={8} align="center">
            <text size={13} weight={600} color="text" noWrap truncate>{c.name}</text>
            {c.isDefault && <Pill variant="compact" hot>Default for new managers</Pill>}
          </row>
          <text {...T.caption} noWrap truncate>{c.computer !== undefined ? `${c.status} · ${c.computer}` : c.status}</text>
        </col>
        <Button key={key("settings")} variant="ghost" onPress={() => dispatch({ type: "harnessSettings", host: c.host, id: c.id })} title="Settings…" />
      </row>
      <row w="full" gap={6} align="center">
        {!c.setUp
          ? <Button key={key("set-up")} variant="secondary" onPress={() => dispatch({ type: "harness", action: { kind: "signIn", host: c.host, id: c.id } })} title={c.signingIn ? "Continue signing in" : "Set up"} />
          : (
            <row gap={6} align="center">
              {c.canSignIn && <Button key={key("sign-in")} variant="primary" onPress={() => dispatch({ type: "harness", action: { kind: "signIn", host: c.host, id: c.id } })} title={c.signingIn ? "Continue signing in" : c.signInAgain ? "Sign in again" : "Sign in"} />}
              {!c.isDefault && <Button key={key("default")} variant="secondary" disabled={c.makingDefault} onPress={() => dispatch({ type: "harnessMakeDefault", host: c.host, id: c.id })} title="Make default" />}
              <Button key={key("check")} variant="ghost" help={CHECK_HELP} disabled={c.checking} onPress={() => dispatch({ type: "harness", action: { kind: "runCheck", host: c.host, id: c.id } })} title="Run the check" />
              {c.canSignOut && <Button key={key("sign-out")} variant="ghost" disabled={c.isDefault} {...(c.isDefault ? {} : { onPress: () => dispatch({ type: "harnessSettings", host: c.host, id: c.id }) })} title="Sign out" />}
            </row>
          )}
      </row>
    </Card>
  );
}

/** A check's results for one harness: a full-width row under the row of cards it is in. */
function CheckResults({ c, animate }: { c: HarnessCard; animate: boolean }) {
  return (
    <col key={`harness-results-${c.host}-${c.id}`} w="full" px={16} py={12} gap={8} radius={10} fill="surface" border="border" borderWidth={1}>
      <text size={12} weight={600} color="text">{`${c.name}: the check`}</text>
      <col w="full" gap={2}>{c.steps.map((s, i) => <CheckRow key={`harness-check-${c.id}-${i}`} density="compact" state={s.state} title={s.title} result={s.result} animate={animate} />)}</col>
      {c.problem !== undefined && <text {...T.caption} color="accent" wrap>{c.problem}</text>}
      <text {...T.caption} color="text-tertiary" wrap>{CHECK_HELP}</text>
    </col>
  );
}

/** Empty cells that keep an unfinished row's cards the width of the others. */
function pads(r: number, n: number) {
  const out = [];
  for (let i = 0; i < n; i++) out.push(<col key={`harness-pad-${r}-${i}`} w={1} grow={1} h={1} px={16} />);
  return out;
}

/** The cards in even rows of `columns`; an unfinished last row keeps its columns, so no card is wider
 * than the others. Results sit under the row of the card they belong to. */
function Grid({ cards, columns, animate }: { cards: HarnessCard[]; columns: number; animate: boolean }) {
  const rows: HarnessCard[][] = [];
  for (let i = 0; i < cards.length; i += columns) rows.push(cards.slice(i, i + columns));
  return (
    <col key="harness-grid" w="full" gap={14}>
      {rows.map((row, r) => (
        <col key={`harness-row-${r}`} w="full" gap={10}>
          <row w="full" gap={14} align="stretch">
            {row.map((c) => <HarnessOverview c={c} />)}
            {pads(r, columns - row.length)}
          </row>
          {row.filter((c) => c.steps.length > 0).map((c) => <CheckResults c={c} animate={animate} />)}
        </col>
      ))}
    </col>
  );
}

function Onboarding({ resume }: { resume?: string }) {
  return (
    <col w="full" pad={16} gap={4} radius={10} fill="surface" border="border" borderWidth={1}>
      <row w="full" gap={12} align="center">
        <col grow={1} minW={0} gap={2}>
          <text size={13} weight={600} color="text">{resume !== undefined ? `${resume} is under way` : "Not set up with an agent"}</text>
          <text {...T.caption} wrap>{resume !== undefined
            ? "Its conversation with the agent is still there. Resume it, rather than starting another."
            : "An agent can walk you through a repository, a manager and its access."}</text>
        </col>
        {resume !== undefined
          ? <Button key="harnesses-resume-onboarding" variant="secondary" onPress={() => dispatch({ type: "onboarding", action: { kind: "start" } })} title="Resume onboarding" />
          : <Button key="harnesses-set-up-with-agent" variant="secondary" onPress={() => dispatch({ type: "shell", action: { what: "newManager" } })} title="Set up with an agent" />}
      </row>
    </col>
  );
}

/** Harnesses and Usage, the page's two tabs. */
function Tabs({ on }: { on: HarnessTab }) {
  const tabs: { tab: HarnessTab; title: string }[] = [{ tab: "harnesses", title: "Harnesses" }, { tab: "usage", title: "Usage" }];
  return (
    <row gap={22} w="full">
      {tabs.map((t) => (
        <col key={`harnesses-tab-${t.tab}`} gap={6} role="tab" label={t.title} selected={t.tab === on} cursor="pointer" focusable
          onPress={() => dispatch({ type: "shell", action: { what: "harnessesTab", tab: t.tab } })}>
          <text size={13} weight={t.tab === on ? 600 : 400} color={t.tab === on ? "text" : "text-secondary"}>{t.title}</text>
          <box w="full" h={2} fill={t.tab === on ? "accent" : "canvas"} />
        </col>
      ))}
    </row>
  );
}

function Page(p: { tab: HarnessTab; intro: string; children?: Child }) {
  return (
    <col key="harnesses-page" w="full" grow={1} minH={0} px={40} py={28} gap={14} scrollY fill="canvas" align="center">
      <col w="full" maxW={1500} gap={14}>
        <col w="full" gap={6}>
          <text size={22} weight={600} color="text" role="heading" label="Harnesses">Harnesses</text>
          <text size={13} color="text-secondary" wrap>{p.intro}</text>
        </col>
        <Tabs on={p.tab} />
        {p.children}
      </col>
    </col>
  );
}

function Window({ c, w, i }: { c: LimitCard; w: LimitWindow; i: number }) {
  return (
    <row key={`usage-win-${c.name}-${i}`} w="full" gap={10} align="center">
      <text size={12} color="text" w={104} noWrap>{w.title}</text>
      <UsageMeter variant="limits" used={w.used} hot={w.hot} />
      <text size={12} weight={600} color={w.hot ? "accent" : "text"} w={38}>{w.percent}</text>
      <text {...T.caption} w={104} noWrap truncate>{w.reset}</text>
    </row>
  );
}

/** One harness's limits: its windows with their resets, and a verdict. */
function Limits({ c }: { c: LimitCard }) {
  return (
    <col key={`usage-limits-${c.name}`} grow={1} w={420} pad={16} gap={12} radius={12} fill="surface"
      border={c.close ? "accent" : "border"} borderWidth={1}>
      <row w="full" gap={10} align="center">
        <Avatar agent={c.agent} name={c.name} size={28} />
        <col grow={1} minW={0} gap={1}>
          <text size={13} weight={600} color="text" noWrap truncate>{c.name}</text>
          <text {...T.caption} noWrap truncate>{c.by}</text>
        </col>
        <Pill variant="compact" hot={c.close}>{c.verdict}</Pill>
      </row>
      {c.windows.map((w, i) => <Window c={c} w={w} i={i} />)}
    </col>
  );
}

/** The harnesses whose usage Discobox can't read. */
function NoUsageCard({ none }: { none: NoUsage[] }) {
  return (
    <col key="usage-none" w={260} grow={1} pad={16} gap={8} radius={12} fill="canvas" border="border" borderWidth={1}>
      <text size={13} weight={600} color="text">No usage reported</text>
      {none.map((n, i) => (
        <row key={`usage-none-${i}`} w="full" gap={8} align="center">
          <Dot ring size={7} />
          <text size={12} color="text" grow={1} minW={0} noWrap truncate>{n.name}</text>
          {n.setUp ? <text {...T.caption} noWrap>{n.signIn}</text> : <Link k={`usage-set-up-${i}`} onPress={() => dispatch({ type: "harnessManage" })}>Set up</Link>}
        </row>
      ))}
      <text {...T.caption} wrap w="full">Discobox only sees usage a provider reports in its answers: Claude and ChatGPT sign-ins today.</text>
    </col>
  );
}

function UsageTab({ u }: { u: UsagePageModel }) {
  return (
    <col w="full" gap={14}>
      {u.delayed !== undefined && u.cards.length > 0 && <text {...T.caption} color="accent" wrap help={u.delayed}>Refresh delayed</text>}
      {u.cards.length === 0 && u.none.length === 0 && (
        <col w="full" pad={16} gap={4} radius={10} fill="surface" border="border" borderWidth={1}>
          <text size={13} weight={600} color="text">No usage to show</text>
          <text {...T.caption} wrap>{u.delayed ?? "No harness has reported usage yet."}</text>
        </col>
      )}
      <row w="full" gap={14} wrap align="start">
        {u.cards.map((c) => <Limits c={c} />)}
        {u.none.length > 0 && <NoUsageCard none={u.none} />}
      </row>
      <row w="full" gap={8} align="start" pt={2}>
        <text {...T.caption} color="text-secondary" weight={600} noWrap>Where this comes from</text>
        <text {...T.caption} color="text-tertiary" wrap grow={1} minW={0}>{WHERE}</text>
      </row>
    </col>
  );
}

export function harnessesPage(_view: unknown, m: HarnessesPageModel) {
  if (m.tab === "usage" && m.usage !== undefined) {
    return <Page tab="usage" intro={USAGE_INTRO}><UsageTab u={m.usage} /></Page>;
  }
  return (
    <Page tab="harnesses" intro={INTRO}>
      <Heading variant="with-help" text="HARNESSES" help="New managers run the default. A manager keeps the harness it started with." />
      {m.error !== undefined && !m.loaded && <text {...T.caption} color="accent" wrap>{m.error}</text>}
      {!m.loaded && m.error === undefined && <text {...T.caption}>Reading harnesses…</text>}
      {m.defaultError !== undefined && <text {...T.caption} color="accent" wrap>{m.defaultError}</text>}
      <Grid cards={m.cards} columns={m.columns} animate={m.animate} />
      {m.cards.some((c) => c.isDefault && c.setUp && c.canSignOut) && <text {...T.caption} color="text-tertiary" wrap>{DEFAULT_HELP}</text>}
      {m.cards.some((c) => c.setUp) && <text {...T.caption} color="text-tertiary" wrap>{`Run the check: ${CHECK_HELP}`}</text>}
      <Heading variant="with-help" text="ONBOARDING" />
      <Onboarding resume={m.resume} />
    </Page>
  );
}
