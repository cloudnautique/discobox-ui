// Onboarding, step 1 of 2 (docs/design/new-shell/SPEC.md §10), from src/ui/psycho/onboarding.rs:
// pick the harness, sign it in, check that it runs. Copy is verbatim from the prototype's
// harness.tsx. Signing in is harness management's (Set up); pasting a key isn't drawn yet.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { Choice, ComputerChoice, Elsewhere, HarnessStepModel } from "../model";
import type { CheckStep } from "../model";
import { Dot, Hairline, Tile } from "../shell/kit";
import { Label, T } from "../kit/text";
import { Button, Link } from "../kit/buttons";

const INTRO = "Every box runs a harness: the coding agent that works in it. Nothing runs without one, so it comes first. Pick one, sign it in, and check that it runs. It then sets you up in a conversation, running in a box of its own, and your managers run it too.";
const CHECK_HELP = "The check starts a short-lived box on this harness, asks it to say hello, then removes the box. A pass means the harness started, signed in and answered; a failure names the step that failed and why. Fix it and run the check again, or pick another harness.";

function Section(p: { n: string; title: string; done: boolean; children?: Child }) {
  return (
    <row w="full" gap={14} align="start">
      <row w={24} h={24} radius={12} center fill={p.done ? "text" : "canvas"} border={p.done ? "text" : "border"} borderWidth={1}>
        <text size={11} weight={700} color={p.done ? "canvas" : "text-secondary"}>{p.done ? "✓" : p.n}</text>
      </row>
      <col gap={10} grow={1} minW={0}>
        <text size={15} weight={600} color="text">{p.title}</text>
        {p.children}
      </col>
    </row>
  );
}

function Radio({ on }: { on: boolean }) {
  return (
    <row w={16} h={16} radius={8} center border={on ? "accent" : "border"} borderWidth={1.5}>
      {on && <box w={8} h={8} radius={4} fill="accent" />}
    </row>
  );
}

function Pick({ c, locked }: { c: Choice; locked: boolean }) {
  return (
    <col key={`onboarding-harness-${c.host}-${c.id}`} grow={1} w={1} minW={0} pad={14} gap={8} radius={12}
      fill={c.selected ? "selection" : "surface"} border={c.selected ? "accent" : "border"} borderWidth={1}
      role="radio" label={c.name} selected={c.selected} opacity={locked && !c.selected ? 0.5 : 1}
      {...(locked ? {} : { cursor: "pointer" as const, focusable: true, hover: c.selected ? "selection" as const : "hover" as const, onPress: () => dispatch({ type: "onboarding", action: { kind: "choose", host: c.host, id: c.id } }) })}>
      <row w="full" gap={10} align="center">
        <Tile dark={c.selected}>{c.name.slice(0, 1).toUpperCase()}</Tile>
        <col grow={1} minW={0} gap={1}>
          <text size={13} weight={600} color="text" noWrap truncate>{c.name}</text>
          <text {...T.caption} noWrap truncate>{c.by}</text>
        </col>
        <Radio on={c.selected} />
      </row>
    </col>
  );
}

function Computers({ cs }: { cs: ComputerChoice[] }) {
  return (
    <row w="full" gap={8} wrap>
      {cs.map((c) => (
        <row key={`onboarding-computer-${c.host}`} h={30} px={12} center radius={15} gap={6}
          fill={c.selected ? "selection" : "surface"} border={c.selected ? "accent" : "border"} borderWidth={1}
          role="radio" label={c.name} selected={c.selected} cursor="pointer" focusable hover={c.selected ? "selection" : "hover"}
          onPress={() => dispatch({ type: "onboarding", action: { kind: "computer", host: c.host } })}>
          <text size={12} weight={600} color="text" noWrap>{c.name}</text>
        </row>
      ))}
    </row>
  );
}

function Existing({ e }: { e: Elsewhere }) {
  return (
    <row key={`onboarding-elsewhere-${e.host}`} w="full" gap={8} align="center" px={12} py={8} radius={8} fill="surface" border="border" borderWidth={1}>
      <text {...T.caption} grow={1} minW={0} wrap>{`${e.title} is already on ${e.computer}. Continue it there, or start a new one here.`}</text>
      <Link k={`onboarding-continue-on-${e.host}`} onPress={() => dispatch({ type: "onboarding", action: { kind: "continueOn", host: e.host } })}>{`Continue on ${e.computer}`}</Link>
    </row>
  );
}

function Rows({ cs, locked }: { cs: Choice[]; locked: boolean }) {
  const rows: Choice[][] = [];
  for (let i = 0; i < cs.length; i += 2) rows.push(cs.slice(i, i + 2));
  return (
    <col w="full" gap={10}>
      {rows.map((r, i) => (
        <row key={`onboarding-row-${i}`} w="full" gap={12}>
          {r.map((c) => <Pick c={c} locked={locked} />)}
          {r.length === 1 && <box grow={1} w={1} />}
        </row>
      ))}
    </col>
  );
}

function Step({ s, i, animate }: { s: CheckStep; i: number; animate: boolean }) {
  return (
    <row key={`onboarding-check-${i}`} w="full" h={28} gap={10} align="center">
      <row w={18} center>
        {s.state === "done" ? <row w={16} h={16} radius={8} center fill="text"><text size={9} weight={700} color="canvas">✓</text></row>
          : s.state === "failed" ? <row w={16} h={16} radius={8} center fill="accent"><text size={9} weight={700} color="on-accent">!</text></row>
          : s.state === "now" ? <statusLight light="on" working animate={animate} />
          : <Dot ring size={10} />}
      </row>
      <text size={12} color={s.state === "next" ? "text-tertiary" : "text"} grow={1} minW={0} noWrap truncate>{s.title}</text>
      {s.result !== undefined && <text size={11} mono color="text-secondary" noWrap truncate>{s.result}</text>}
    </row>
  );
}

export function onboardingHarness(_view: unknown, m: HarnessStepModel) {
  const picked = m.host !== undefined && m.id !== undefined;
  return (
    <col key="onboarding-harness" w="full" grow={1} minH={0} fill="canvas">
      <col w="full" grow={1} minH={0} px={48} pt={36} pb={24} gap={26} scrollY align="center">
        <col w="full" maxW={680} gap={6}>
          <Label>Step 1 of 2</Label>
          <text size={26} weight={600} color="text" role="heading" label="Set up a harness">Set up a harness</text>
          <text size={13} color="text-secondary" wrap>{INTRO}</text>
        </col>
        <col w="full" maxW={680} gap={24}>
          {m.computers.length > 0 && (
            <Section n="•" title="Computer" done={m.computer !== undefined}>
              <text {...T.caption} wrap>Where the manager runs. Its box, and the managers it makes, live on this computer.</text>
              <Computers cs={m.computers} />
            </Section>
          )}
          {m.elsewhere.map((e) => <Existing e={e} />)}
          {m.nameOnly !== undefined && (
            <row key="onboarding-name-only" w="full" gap={8} align="center" px={12} py={8} radius={8} fill="surface" border="border" borderWidth={1}>
              <text {...T.caption} grow={1} minW={0} wrap>{`A box named “${m.nameOnly}” is on this computer, but Discobox didn’t make it. Continue this conversation? It stays yours: it won’t be archived.`}</text>
              <Link k="onboarding-adopt" onPress={() => dispatch({ type: "onboarding", action: { kind: "adopt" } })}>Continue this conversation</Link>
            </row>
          )}
          <Section n="1" title={m.computer !== undefined ? `Harness on ${m.computer}` : "Harness"} done={picked}>
            {!m.loaded && <text {...T.caption}>Reading harnesses…</text>}
            {m.loaded && m.choices.length === 0 && <text {...T.caption} wrap>This computer offers no harnesses yet.</text>}
            <Rows cs={m.choices} locked={m.checking} />
          </Section>
          <Section n="2" title={m.name !== "" ? `Sign ${m.name} in` : "Sign it in"} done={m.signedIn}>
            <col w="full" gap={8}>
              <text size={13} weight={600} color="text">{m.name !== "" ? `${m.name} signs in the way it always does, in a box of its own.` : "Pick a harness first."}</text>
              {m.signedIn
                ? <row gap={8} align="center"><Dot color="text" size={6} /><text size={12} color="text">{m.signIn}</text></row>
                : picked && <row><Button key="onboarding-sign-in" variant="secondary" onPress={() => dispatch({ type: "harness", action: { kind: "signIn", host: m.host ?? "", id: m.id ?? "" } })}>{m.signingIn ? "Continue signing in" : `Sign ${m.name} in`}</Button></row>}
            </col>
          </Section>
          <Section n="3" title="Check it runs" done={m.ready}>
            <col w="full" gap={4}>
              {m.steps.map((s, i) => <Step s={s} i={i} animate={m.animate} />)}
              {m.steps.length === 0 && (
                <row pt={2}>
                  <Button key="onboarding-check" variant="secondary" help={CHECK_HELP} disabled={!m.signedIn || m.checking}
                    onPress={() => dispatch({ type: "harness", action: { kind: "runCheck", host: m.host ?? "", id: m.id ?? "" } })}>Run the check</Button>
                </row>
              )}
              {m.steps.length > 0 && !m.checking && !m.ready && (
                <row pt={4}><Button key="onboarding-check-again" variant="secondary" onPress={() => dispatch({ type: "harness", action: { kind: "runCheck", host: m.host ?? "", id: m.id ?? "" } })}>Run the check again</Button></row>
              )}
              {m.problem !== undefined && <text {...T.caption} color="accent" wrap>{m.problem}</text>}
              <text {...T.caption} color="text-tertiary" wrap pt={4}>{CHECK_HELP}</text>
            </col>
          </Section>
        </col>
      </col>
      <Hairline />
      <row w="full" px={48} py={14} gap={12} align="center">
        {m.error !== undefined
          ? <text {...T.caption} color="accent" grow={1} minW={0} wrap>{m.error}</text>
          : m.startNote !== undefined ? <text {...T.caption} grow={1} minW={0} wrap>{m.startNote}</text>
          : <box grow={1} />}
        {m.canCancel && <Button key="onboarding-cancel" variant="ghost" onPress={() => dispatch({ type: "onboardingCancel" })}>Cancel</Button>}
        <Button key="onboarding-start" variant="primary" disabled={m.startNote !== undefined || m.starting} onPress={() => dispatch({ type: "onboarding", action: { kind: "start" } })}>{m.error !== undefined ? "Try again" : m.start}</Button>
      </row>
    </col>
  );
}
