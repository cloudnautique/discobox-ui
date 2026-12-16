// Onboarding, step 2 of 2 (docs/design/new-shell/SPEC.md §11), from src/ui/psycho/onboarding.rs:
// the onboarding box's own terminal (Rust, in the `onboarding-terminal` slot) with the requests
// its agent raised pinned under it, and what is settled so far beside it. The Chat tab comes with
// the hook-event parsing (slice 12), so only Terminal shows. Copy is verbatim from agent.tsx.
import { dispatch } from "@app";
import type { AgentStepModel, GithubCard, HandOver, Need, ProposalCard } from "../model";
import { Label, T } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { Card } from "../kit/cards";
import { Dot } from "../kit/indicators";
import { Fact, Header, ProgressRow } from "../kit/rows";

const MAY = "Read what you let it read, ask you questions, and propose. It can’t grant access or create tasks: Discobox creates what you confirm, as you, and only you turn on Discobox API access.";
const MAY_CREATE = "Read what you let it read, ask you questions, and draft. It can create tasks for you: the manager, once you say yes in the chat, then hand it over to you. Only you can approve access: that stays with you in Needs you.";

/** An access request the agent raised. Answered in the approval sheet, with Details…. */
function AccessRequest({ n }: { n: Need }) {
  return (
    <Card variant="callout" key={`onboarding-need-${n.id}`}>
      <row gap={8} align="center">
        <Dot color="accent" size={7} />
        <Label>{`Access request · ${n.boxName}`}</Label>
        <box grow={1} />
        <text {...T.caption} color="text-secondary">{n.kind === "apiAccess" ? "Only you can turn it on" : "Only you can answer"}</text>
      </row>
      <text size={13} weight={600} color="text" wrap>{n.short}</text>
      <row gap={8}>
        <Button key={`onboarding-details-${n.id}`} variant="primary" onPress={() => dispatch({ type: "shell", action: { what: "review", host: n.host, kind: n.kind, id: n.id } })} title="Details…" />
      </row>
    </Card>
  );
}

/** How the manager gets GitHub: an existing secret, or a pasted token. Says plainly what it grants. */
function Github({ g, created }: { g: GithubCard; created: boolean }) {
  return (
    <col key="onboarding-github" w="full" gap={6}>
      <Label>GitHub access for the manager</Label>
      {!created && (
        <row w="full" gap={6} wrap>
          {g.choices.map((c) => (
            <Button key={`onboarding-github-${c.id}`} variant={c.selected ? "primary" : "ghost"} onPress={() => dispatch({ type: "github", action: { kind: "choose", choice: c.id } })} title={c.label} />
          ))}
        </row>
      )}
      {g.paste && <col w="full"><slot name="onboarding-github-token" /></col>}
      <row><Link k="onboarding-github-accounts" onPress={() => dispatch({ type: "shell", action: { what: "setup", target: "credentials" } })}>GitHub accounts…</Link></row>
      <text {...T.caption} wrap>{g.grants}</text>
      {g.note !== undefined && <text {...T.caption} color="text-secondary" wrap>{g.note}</text>}
      {g.kept !== undefined && (
        <col w="full" gap={6}>
          <text {...T.caption} wrap>{`Your token is saved as ${g.kept}. Try again uses it; or delete it.`}</text>
          <row><Button key={`onboarding-github-discard${g.keptBind}`} variant="secondary" disabled={g.discarding} onPress={() => dispatch({ type: "github", action: { kind: "discard", id: g.keptId ?? "" } })} title={g.discarding ? "Deleting…" : "Delete the saved secret"} /></row>
        </col>
      )}
    </col>
  );
}

/** What the agent proposed. Discobox creates it, as you: the agent can’t create boxes. */
function Proposal({ p, agent, computer }: { p: ProposalCard; agent: string; computer?: string }) {
  const created = p.state === "created";
  return (
    <col key="onboarding-proposal" w="full" pad={14} gap={8} radius={10} fill="selection" border="border" borderWidth={1}>
      <Label>New manager</Label>
      <text size={13} weight={600} color="text" wrap>{p.name}</text>
      <Fact variant="row" label="Works on" key="onboarding-fact-Works on" value={p.repo} />
      {p.watch.some((w) => w !== p.repo) && <Fact variant="row" label="Watches" key="onboarding-fact-Watches" value={p.watch.join(", ")} />}
      <Fact variant="row" label="Fork" key="onboarding-fact-Fork" value={p.fork} />
      <Fact variant="row" label="Its own repo" key="onboarding-fact-Its own repo" value={p.configRepo !== "" ? p.configRepo : "None yet"} />
      {p.factory !== "" && <Fact variant="row" label="Source" key="onboarding-fact-Source" value={p.factory} />}
      {p.job !== "" && <Fact variant="row" label="Standing job" key="onboarding-fact-Standing job" value={p.job} />}
      <Fact variant="row" label="Created by" key="onboarding-fact-Created by" value="You, in a task of its own" />
      {!created && p.files.length > 0 && (
        <col w="full" gap={4} key="onboarding-files">
          <text {...T.caption} color="text-secondary">{`${p.files.length} edited ${p.files.length === 1 ? "file is" : "files are"} copied into it`}</text>
          <col w="full" gap={2}>{p.files.map((f) => <text size={11} color="text" wrap selectable>{f}</text>)}</col>
        </col>
      )}
      <Github g={p.github} created={created} />
      {created ? (
        <col w="full" gap={8}>
          <text size={12} weight={600} color="text">Created</text>
          <text {...T.caption} wrap>{`You created ${p.name} from ${p.factory}. It’s a task of its own, not part of this one.`}</text>
          {p.filesNote !== undefined && <text {...T.caption} wrap>{p.filesNote}</text>}
          <row gap={8}>
            <Button key="onboarding-open-manager" variant="primary" onPress={() => dispatch({ type: "onboarding", action: { kind: "openManager" } })} title={`Open ${p.name}`} />
          </row>
        </col>
      ) : (
        <col w="full" gap={8}>
          <row gap={8}>
            <Button key={`onboarding-create${p.bind}`} variant="primary" disabled={p.state === "creating"} onPress={() => dispatch({ type: "onboarding", action: { kind: "create", shown: p.signature } })} title={p.state === "creating" ? "Creating…" : p.retryBlocked ? "Dismiss" : p.note !== undefined ? "Try again" : "Create it"} />
          </row>
          {p.note !== undefined && <text {...T.caption} color="accent" wrap>{p.note}</text>}
          <text {...T.caption} wrap>{`Proposed by ${agent}${computer !== undefined ? ` on ${computer}` : ""}. Discobox creates it as you; the agent can’t create tasks.`}</text>
        </col>
      )}
    </col>
  );
}


/** The agent makes the manager: its draft configuration, read-only, and what it changes. */
function HandOverCard({ h }: { h: HandOver }) {
  return (
    <col key="onboarding-handover" w="full" pad={14} gap={8} radius={10} fill="selection" border="border" borderWidth={1}>
      <Label>{h.created ? "Manager created" : "New manager"}</Label>
      {h.name !== "" && <text size={13} weight={600} color="text" wrap>{h.name}</text>}
      {h.repo !== "" && <Fact variant="row" label="Its own copy" key="onboarding-fact-Its own copy" value={h.repo} />}
      <Fact variant="row" label="Harness" key="onboarding-fact-Harness" value="Claude Code, fixed: the manager’s start skill runs claude --bg." />
      {h.draft !== "" && (
        <col w="full" gap={4}>
          <text {...T.caption} color="text-secondary">manager.yaml, as drafted (read-only; the agent edits it)</text>
          <col w="full" h={80} pad={8} radius={6} fill="canvas" border="border" borderWidth={1} scrollY>
            <text size={11} color="text" wrap selectable>{h.draft}</text>
          </col>
        </col>
      )}
      {h.diff !== "" && (
        <col w="full" gap={4}>
          <text {...T.caption} color="text-secondary">What it changes from the upstream manager.yaml</text>
          <col w="full" h={96} pad={8} radius={6} fill="canvas" border="border" borderWidth={1} scrollY>
            <text size={11} color="text" wrap selectable>{h.diff}</text>
          </col>
        </col>
      )}
      {h.files.length > 0 && (
        <col w="full" gap={4}>
          <text {...T.caption} color="text-secondary">{`Files it changes in its copy (${h.files.length})`}</text>
          <col w="full" gap={2}>{h.files.map((f) => <text size={11} color="text" wrap selectable>{f}</text>)}</col>
        </col>
      )}
      <text {...T.caption} wrap>A copy of the manager repository is public if its repository is, so manager.yaml must hold no personal data.</text>
      {h.created ? (
        <row gap={8}>
          <Button key="onboarding-open-manager" variant="primary" onPress={() => dispatch({ type: "onboarding", action: { kind: "openManager" } })} title={`Open ${h.name}`} />
        </row>
      ) : (
        <text {...T.caption} wrap>It makes the manager when you say yes in the chat. Nothing is created before that.</text>
      )}
    </col>
  );
}

export function onboardingAgent(_view: unknown, m: AgentStepModel) {
  return (
    <col key="onboarding-agent" w="full" grow={1} minH={0} fill="canvas">
      <Header variant="session" title={`Getting started with ${m.agent}`}
        subtitle={`Step 2 of 2 · its live session in the onboarding task${m.computer !== undefined ? ` on ${m.computer}` : ""}`}>
      <row gap={2} pad={2} radius={8} fill="hover">
        <row h={26} px={8} center radius={6} fill="surface" border="border" borderWidth={1} role="tab" label="Terminal" selected>
          <text size={12} weight={600} color="text" noWrap>Terminal</text>
        </row>
      </row>
      <Button key="onboarding-harness-settings" variant="ghost" onPress={() => dispatch({ type: "harnessManage" })} title="Harness settings" />
      </Header>
      {m.resting !== "" && (
        <row key="onboarding-resting" w="full" px={18} py={8} gap={10} align="center" fill="surface">
          <text size={12} color="text" grow={1} minW={0} wrap>
            {m.resting === "starting" ? "Getting started is starting…"
              : m.resting === "failed" ? "Getting started failed to start. Use Harness settings, or start it again from the sidebar."
              : "Getting started is stopped. Start it to carry on the conversation."}
          </text>
          {m.canStart && <Button key="onboarding-resume" variant="primary" onPress={() => dispatch({ type: "onboarding", action: { kind: "resume" } })} title="Start it" />}
        </row>
      )}
      <row w="full" grow={1} minH={0}>
        <col grow={1} minW={0} h="full">
          <col grow={1} minH={0} w="full"><slot name="onboarding-terminal" /></col>
          {m.handOver !== undefined && (m.handOver.name !== "" || m.handOver.draft !== "" || m.handOver.created) && (
            <col w="full" px={14} py={10} maxH={300} scrollY><HandOverCard h={m.handOver} /></col>
          )}
          {m.proposal !== undefined && (
            <col w="full" px={14} py={10}><Proposal p={m.proposal} agent={m.agent} computer={m.computer} /></col>
          )}
          {m.needs.length > 0 && (
            <col w="full" px={14} py={10} gap={8}>
              {m.needs.map((n) => <AccessRequest n={n} />)}
            </col>
          )}
        </col>
        <box w={1} h="full" fill="border" />
        <col w={290} h="full" pad={16} gap={14} scrollY>
          <col w="full" gap={8}>
            <Label>So far</Label>
            {m.soFar.map((r) => <ProgressRow label={r.label} value={r.value} state={r.state} />)}
          </col>
          <col w="full" gap={6}>
            <Label>What it may do</Label>
            <text {...T.caption} wrap>{m.handOver !== undefined ? MAY_CREATE : MAY}</text>
          </col>
        </col>
      </row>
    </col>
  );
}
