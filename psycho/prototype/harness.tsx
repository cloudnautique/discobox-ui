// Onboarding, step 1: the harness. Pick the agent that runs onboarding, sign it in or attach its
// key as a credential, and check that it starts and answers. Everything after this is the agent's
// conversation (agent.tsx). Nothing is installed or signed in: the check plays on the
// prototype's clock.
import type { HarnessModel, PrototypeModel } from "../model";
import { Btn, C, Card, Dot, Hairline, Label, Link, P, Pill, Radio, T, Tile, go } from "./kit";
import { AGENTS, checks, computerName } from "./copy";

function Section(p: { n: string; title: string; done: boolean; children?: unknown }) {
  return (
    <row w="full" gap={14} align="start">
      <row w={24} h={24} radius={12} center fill={p.done ? C.ink : C.window} border={p.done ? C.ink : C.lineStrong} borderWidth={1}>
        <text size={11} weight={700} color={p.done ? C.inverse : C.ink2}>{p.done ? "✓" : p.n}</text>
      </row>
      <col gap={10} grow={1} minW={0}>
        <text {...T.title}>{p.title}</text>
        {p.children as never}
      </col>
    </row>
  );
}

function AgentCard({ h, i }: { h: HarnessModel; i: number }) {
  const a = AGENTS[i]!;
  const on = h.agent === i;
  const locked = h.started && !on;
  return (
    <col key={`harness-agent-${i}`} grow={1} minW={0} pad={14} gap={8} radius={12} fill={on ? C.accentSoft : C.window}
      border={on ? C.accentLine : C.line} borderWidth={1} role="radio" label={a.name} selected={on}
      opacity={locked ? 0.5 : 1} {...(h.started ? {} : { cursor: "pointer" as const, focusable: true, hover: on ? C.accentSoft : C.hover, onPress: go({ op: "pickAgent", index: i }) })}>
      <row w="full" gap={10} align="center">
        <Tile accent={on}>{a.name.slice(0, 1)}</Tile>
        <col grow={1} minW={0} gap={1}>
          <text {...T.headline}>{a.name}</text>
          <text {...T.caption}>{a.by}</text>
        </col>
        <Radio on={on} />
      </row>
    </col>
  );
}

function SignIn({ h }: { h: HarnessModel }) {
  const a = AGENTS[h.agent] ?? AGENTS[0]!;
  const option = (i: number, title: string, help: string) => (
    <row key={`harness-auth-${i}`} w="full" gap={10} align="start" role="radio" label={title} selected={h.auth === i}
      {...(h.checked === undefined ? { cursor: "pointer" as const, focusable: true, onPress: go({ op: "pickAuth", index: i }) } : {})}>
      <Radio on={h.auth === i} />
      <col gap={2} grow={1} minW={0}>
        <text {...T.headline}>{title}</text>
        <P>{help}</P>
      </col>
    </row>
  );
  return (
    <col w="full" gap={12}>
      {option(0, a.account, `${a.name} signs in the way it always does. Its login stays in the onboarding box.`)}
      {option(1, `Use an ${a.key}`, `Saved as a credential. The box gets a stand-in that only works against ${a.by}’s API.`)}
      {h.auth === 0
        ? h.signedIn
          ? <row gap={8} align="center" pl={26}><Dot color={C.ink} size={6} /><text {...T.callout}>Signed in</text><Pill outline>Simulated</Pill></row>
          : <row pl={26}><Btn k="harness-sign-in" onPress={go({ op: "signIn" })}>{a.account}</Btn></row>
        : h.key !== undefined
          ? <row gap={8} align="center" pl={26}><Dot color={C.ink} size={6} /><text {...T.callout}>{`Saved as “${h.key}” in Credentials`}</text></row>
          : (
            <row w="full" gap={8} align="center" pl={26}>
              <col grow={1} minW={0}><protoField field="token" placeholder={`Paste your ${a.key}`} mono /></col>
              <Btn k="harness-attach" disabled={!h.keyOk} onPress={go({ op: "attachKey" })}>Attach</Btn>
            </row>
          )}
    </col>
  );
}

function Check({ h, computer }: { h: HarnessModel; computer: string }) {
  const steps = checks(h.agent, computer);
  const done = h.checked ?? 0;
  return (
    <col w="full" gap={4}>
      {steps.map(([title, result], i) => {
        const state = h.checked === undefined ? "next" : i < done ? "done" : i === done ? "now" : "next";
        return (
          <row key={`harness-check-${i}`} w="full" h={28} gap={10} align="center">
            <row w={18} center>
              {state === "done" ? <row w={16} h={16} radius={8} center fill={C.ink}><text size={9} weight={700} color={C.inverse}>✓</text></row>
                : state === "now" ? <spinner size={12} /> : <Dot ring size={10} />}
            </row>
            <text {...T.callout} color={state === "next" ? C.ink3 : C.ink} grow={1}>{title}</text>
            {state === "done" && <text {...T.mono} color={C.ink2} noWrap truncate>{result}</text>}
          </row>
        );
      })}
      {h.checked === undefined && (
        <row pt={6}><Btn k="harness-check" disabled={!h.signedIn} onPress={go({ op: "checkHarness" })}>Run the check</Btn></row>
      )}
    </col>
  );
}

export function Harness({ m }: { m: PrototypeModel }) {
  const h = m.harness;
  if (h === undefined) return <col grow={1} />;
  const a = AGENTS[h.agent] ?? AGENTS[0]!;
  const computer = computerName(m);
  return (
    <col grow={1} h="full" minW={0} fill={C.window}>
      <col grow={1} minH={0} w="full" px={48} pt={36} pb={24} gap={26} scrollY align="center">
        <col maxW={680} w="full" gap={6}>
          <row gap={8} align="center"><Label>{`Step 1 of 2 · Connected to ${computer}`}</Label><Pill>Prototype · sample data</Pill></row>
          <text {...T.display}>Choose the agent that sets you up</text>
          <P style={T.bodySecondary}>{`Onboarding is a conversation with a coding agent, running in a box on ${computer}. It walks you through your factory, your first manager and its access, and asks you before anything is granted. Pick one, sign it in, and check that it runs. Your managers can use the same agent later.`}</P>
        </col>
        <col maxW={680} w="full" gap={24}>
          <Section n="1" title="Agent" done={h.signedIn}>
            <row w="full" gap={12}>{AGENTS.map((_, i) => <AgentCard h={h} i={i} />)}</row>
          </Section>
          <Section n="2" title={`Sign ${a.name} in`} done={h.signedIn}>
            <SignIn h={h} />
          </Section>
          <Section n="3" title="Check it runs" done={h.ready}>
            <Check h={h} computer={computer} />
          </Section>
        </col>
      </col>
      <Hairline />
      <row w="full" px={48} py={14} gap={12} align="center">
        <Link k="harness-forms" onPress={go({ op: "begin", fromFactory: true })}>Set up with forms instead</Link>
        <box grow={1} />
        {m.managers.length > 0 && <Btn k="harness-home" kind="ghost" onPress={go({ op: "nav", screen: "home" })}>Cancel</Btn>}
        <Btn k="harness-start" kind="primary" disabled={!h.ready} onPress={go({ op: "startAgent" })}>
          {h.started ? `Back to ${a.name}` : `Start onboarding with ${a.name}`}
        </Btn>
      </row>
    </col>
  );
}

/** The harness in a line, for places that show which agent runs onboarding. */
export function HarnessSummary({ h }: { h: HarnessModel }) {
  const a = AGENTS[h.agent] ?? AGENTS[0]!;
  return (
    <Card pad={12} gap={4}>
      <row gap={10} align="center">
        <Tile size={24}>{a.name.slice(0, 1)}</Tile>
        <text {...T.headline} grow={1}>{a.name}</text>
        <Pill outline>{h.key ?? "Own sign-in"}</Pill>
      </row>
    </Card>
  );
}
