// "Set it up with Claude": what the user does in Discobox (connect the MCP server, then approve
// what Claude asks for) beside what they see in Claude as it sets the manager up. Claude isn't
// really connected: "Simulate Claude" plays the conversation (`claudeLines` in copy.ts) on the
// prototype's clock, and the requests it makes are real prototype approvals.
import type { ClaudeModel, PrototypeModel } from "../model";
import { Btn, C, Card, Dot, Hairline, Label, P, Pill, T, Tile, VLine, go } from "./kit";
import { CLAUDE_FACTORY, CLAUDE_REPO, JOBS, approvalShort, claudeLines, computerName, mcpUrl } from "./copy";

function Mono(p: { children: string }) {
  return (
    <row w="full" px={12} py={10} radius={8} fill={C.canvas} border={C.line} borderWidth={1}>
      <text {...T.mono} color={C.ink} grow={1} wrap>{p.children}</text>
    </row>
  );
}

function Step(p: { n: string; title: string; done: boolean; children?: unknown }) {
  return (
    <row w="full" gap={12} align="start">
      <row w={22} h={22} radius={11} center fill={p.done ? C.ink : C.window} border={p.done ? C.ink : C.lineStrong} borderWidth={1}>
        <text size={10} weight={700} color={p.done ? C.inverse : C.ink2}>{p.done ? "✓" : p.n}</text>
      </row>
      <col gap={8} grow={1} minW={0}>
        <text {...T.headline}>{p.title}</text>
        {p.children as never}
      </col>
    </row>
  );
}

/** One line of progress, as Discobox sees it. */
function Mark(p: { on: boolean; now?: boolean; title: string; detail?: string }) {
  return (
    <row w="full" gap={10} align="center" h={28}>
      <row w={18} center>
        {p.on ? <row w={16} h={16} radius={8} center fill={C.ink}><text size={9} weight={700} color={C.inverse}>✓</text></row>
          : p.now === true ? <Dot color={C.accent} size={10} /> : <Dot ring size={10} />}
      </row>
      <text {...T.callout} color={p.on || p.now === true ? C.ink : C.ink3} grow={1}>{p.title}</text>
      {p.detail !== undefined && <text {...T.caption} noWrap truncate>{p.detail}</text>}
    </row>
  );
}

function Progress({ c, m }: { c: ClaudeModel | undefined; m: PrototypeModel }) {
  if (c === undefined) {
    return (
      <Card pad={16} gap={10}>
        <row gap={8} align="center"><Dot ring size={8} /><text {...T.headline} grow={1}>Waiting for Claude</text></row>
        <P>Nothing has connected yet. In the demo there is no Claude on the other end, so play the conversation it would have.</P>
        <row><Btn k="claude-simulate" kind="primary" onPress={go({ op: "claudeSimulate" })}>Simulate Claude</Btn></row>
      </Card>
    );
  }
  const asks = m.approvals.filter((a) => a.manager === undefined);
  const answered = [c.boxes, c.github].filter((n) => n !== "missing").length;
  const manager = c.manager !== undefined ? m.managers[c.manager] : undefined;
  const job = c.job !== undefined ? JOBS[c.job]?.[0] ?? "" : "";
  return (
    <Card pad={16} gap={4} accent={c.approving}>
      <row gap={8} align="center">
        <Dot color={C.accent} size={8} />
        <text {...T.headline} grow={1}>{manager !== undefined ? `${manager.name} is running` : c.approving ? "Claude is waiting for you" : "Claude is setting it up"}</text>
        <Pill>Simulated</Pill>
      </row>
      <box h={6} />
      <Mark on={c.said >= 2} title="Claude connected" detail={computerName(m)} />
      <Mark on={c.said >= 3} title="Picked a factory" detail={CLAUDE_FACTORY} />
      <Mark on={c.said >= 5} now={c.asking} title="Answered the factory’s questions" detail={c.said >= 5 ? `${CLAUDE_REPO} · ${job}` : "you answer in Claude"} />
      <Mark on={c.said >= 8 && asks.length === 0} now={c.said >= 8 && asks.length > 0} title="Access approved here" detail={c.said >= 8 ? `${answered} of 2` : ""} />
      {asks.map((a) => (
        <row w="full" pl={28} gap={10} align="center" h={34}>
          <text {...T.callout} grow={1}>{approvalShort(a)}</text>
          <Btn k={`claude-review-${a.id}`} small kind="primary" onPress={go({ op: "review", id: a.id })}>Review</Btn>
        </row>
      ))}
      <Mark on={manager !== undefined} title="Manager started" detail={manager?.name ?? ""} />
      {manager !== undefined && c.manager !== undefined && (
        <row pt={8}><Btn k="claude-open" kind="primary" onPress={go({ op: "openManager", index: c.manager })}>{`Open ${manager.name}`}</Btn></row>
      )}
    </Card>
  );
}

/** What the user sees in Claude: the conversation so far, and the reply it waits for. */
function Chat({ c, m }: { c: ClaudeModel | undefined; m: PrototypeModel }) {
  const lines = c !== undefined ? claudeLines(computerName(m), c.job, c.boxes, c.github).slice(0, c.said) : [];
  const typing = c !== undefined && !c.asking && !c.approving && c.said < 11;
  return (
    <col w={430} h="full" fill={C.canvas}>
      <row w="full" px={18} py={12} gap={8} align="center">
        <Tile size={22}>C</Tile>
        <text {...T.headline} grow={1}>In Claude</text>
        <Pill outline>Simulated</Pill>
      </row>
      <Hairline />
      <col grow={1} minH={0} w="full" px={18} py={16} gap={12} scrollY>
        {c === undefined && <P>Once the MCP server is added, ask Claude to set up a manager. Its side of the conversation shows here.</P>}
        {lines.map((l, i) => l.who === "you"
          ? (
            <row key={`chat-${i}`} w="full" justify="end">
              <col maxW={300} px={12} py={8} radius={10} fill={C.block}><text {...T.body} wrap>{l.text}</text></col>
            </row>
          )
          : l.who === "tool"
            ? (
              <col key={`chat-${i}`} w="full" px={10} py={7} gap={2} radius={8} fill={C.window} border={C.line} borderWidth={1}>
                <text {...T.mono} color={C.ink2}>{`› ${l.tool ?? ""}`}</text>
                <text {...T.caption} color={C.ink} noWrap truncate>{l.text}</text>
              </col>
            )
            : <col key={`chat-${i}`} w="full"><text {...T.body} color={C.ink} wrap>{l.text}</text></col>)}
        {c?.asking === true && (
          <col w="full" gap={8}>
            <Label>Reply</Label>
            {JOBS.slice(0, 3).map(([title], i) => (
              <row key={`chat-reply-${i}`} w="full" px={12} py={8} radius={8} fill={C.window} border={C.accentLine} borderWidth={1}
                role="button" label={title} cursor="pointer" focusable hover={C.accentSoft} onPress={go({ op: "claudeReply", index: i })}>
                <text {...T.callout} color={C.ink}>{title}</text>
              </row>
            ))}
          </col>
        )}
        {c?.approving === true && (
          <row gap={8} align="center"><Dot color={C.accent} size={6} /><text {...T.caption} color={C.accent}>Waiting for you to answer in Discobox…</text></row>
        )}
        {typing && <row gap={8} align="center"><spinner size={12} /><text {...T.caption}>Claude is working…</text></row>}
      </col>
    </col>
  );
}

export function ClaudeSetup({ m }: { m: PrototypeModel }) {
  const c = m.claude;
  const url = mcpUrl(computerName(m));
  return (
    <row grow={1} h="full" minW={0}>
      <col grow={1} minW={0} h="full" fill={C.window} px={40} pt={28} pb={24} gap={20} scrollY>
        <col gap={6} maxW={620} w="full">
          <Label>Set it up with Claude</Label>
          <text {...T.display}>Let Claude set up your manager</text>
          <P style={T.bodySecondary}>{`Add the Discobox MCP server to Claude. Claude asks you what the factory needs to know, sets the manager up on ${computerName(m)}, and you approve its access here. Claude can’t grant access itself.`}</P>
        </col>
        <col maxW={620} w="full" gap={18}>
          <Step n="1" title="Add the Discobox MCP server to Claude" done={c !== undefined}>
            <P>In Claude Code, run:</P>
            <Mono>{`claude mcp add --transport http discobox ${url}`}</Mono>
            <P>In the Claude apps: Settings → Connectors → Add custom connector, with the same URL. Claude signs in to Discobox the first time it connects.</P>
            <text {...T.caption} color={C.ink3}>The URL is a placeholder: the MCP server isn’t built yet.</text>
          </Step>
          <Step n="2" title="Ask Claude for a manager" done={c !== undefined && c.said >= 2}>
            <Mono>{`Set up a Discobox manager for ${CLAUDE_REPO}.`}</Mono>
          </Step>
          <Step n="3" title="Approve what it asks for, here" done={c !== undefined && c.boxes !== "missing" && c.github !== "missing"}>
            <P>It asks for the Discobox API, to run its own worker boxes, and GitHub, to push and review on the repo. The requests show up below, in your Inbox and in the sidebar.</P>
          </Step>
          <Progress c={c} m={m} />
        </col>
      </col>
      <VLine />
      <Chat c={c} m={m} />
    </row>
  );
}
