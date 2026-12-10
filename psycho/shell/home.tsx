// Home of the new shell (docs/design/new-shell/SPEC.md §5), from src/ui/psycho/home.rs: where
// the harness stands first, since nothing runs without one; then the managers, or, before the
// first, the way in. Copy is verbatim from the prototype's setup.tsx, minus its demo-only
// "Start over".
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { HomeHarness, HomeManager, HomeModel } from "../model";
import { Btn, Dot, Hairline, Link, T, Tile } from "./kit";

const MANAGER_HELP = "Each manager runs in a box of its own, and its workers in boxes it starts.";
const FIRST_INTRO = "Every box runs a harness: the coding agent that works in it, Claude Code, Codex, OpenCode or GitHub Copilot. Nothing runs without one, so set it up first. Then it sets up your first manager with you.";

const harnesses = () => dispatch({ type: "harnessesTab", tab: "harnesses" });
const newManager = () => dispatch({ type: "shellNewManager" });

function Body(p: { children?: Child }) {
  return (
    <col key="home" w="full" grow={1} minH={0} px={24} py={32} scrollY fill="canvas" align="center">
      {p.children}
    </col>
  );
}

function Para(p: { children: string }) {
  return <text size={13} color="text-secondary" wrap>{p.children}</text>;
}

function Card(p: { accent?: boolean; pad?: number; gap?: number; children?: Child }) {
  return (
    <col w="full" pad={p.pad ?? 16} gap={p.gap ?? 8} radius={12} fill="surface" border={p.accent === true ? "accent" : "border"} borderWidth={1}>
      {p.children}
    </col>
  );
}

function Pill(p: { children: string; hot?: boolean }) {
  const hot = p.hot === true;
  return (
    <row h={20} px={8} center radius={10} fill={hot ? "selection" : "canvas"} border={hot ? "accent" : "border"} borderWidth={1}>
      <text size={11} weight={hot ? 600 : 400} color={hot ? "accent" : "text-secondary"} noWrap>{p.children}</text>
    </row>
  );
}

/** Where the harnesses stand, leading Home. */
function HarnessStatus({ harness, unreadable }: { harness: HomeHarness | undefined; unreadable: boolean }) {
  if (unreadable) {
    return (
      <row key="home-harness-unreadable" w="full" px={14} py={10} gap={10} align="center" radius={10} fill="surface" border="border" borderWidth={1}>
        <Dot ring size={7} />
        <text {...T.caption} grow={1} minW={0} wrap>Harnesses can’t be read with this sign-in, so their state isn’t shown.</text>
      </row>
    );
  }
  if (harness !== undefined) {
    return (
      <row key="home-harness" w="full" px={14} py={10} gap={10} align="center" radius={10} fill="surface" border="border" borderWidth={1}>
        <Tile size={24}>{harness.name.slice(0, 1).toUpperCase()}</Tile>
        <text size={13} weight={600} color="text">{harness.name}</text>
        <Pill>Ready</Pill>
        <text {...T.caption} grow={1} minW={0} noWrap truncate>{harness.note}</text>
        <Link k="home-harnesses" onPress={harnesses}>Harnesses</Link>
      </row>
    );
  }
  return (
    <Card accent>
      <row gap={10} align="center">
        <Dot color="accent" />
        <text size={13} weight={600} color="text" grow={1}>No harness is ready</text>
        <Btn k="home-set-up-harness" kind="primary" onPress={harnesses}>Set up a harness</Btn>
      </row>
      <Para>Every box runs a harness. Sign one in and run its check before you ask for another manager.</Para>
    </Card>
  );
}

function ManagerRow({ g, first }: { g: HomeManager; first: boolean }) {
  return (
    <col key={`home-manager-${g.key.host}-${g.key.box}`} w="full">
      {!first && <Hairline />}
      <row w="full" px={16} py={12} gap={12} align="center">
        <Tile dark size={36}>{g.initials}</Tile>
        <col grow={1} minW={0} gap={2}>
          <text size={13} weight={600} color="text" noWrap truncate>{g.name}</text>
          <text {...T.caption} noWrap truncate>{g.subtitle}</text>
        </col>
        <Pill hot={g.attention}>{g.status}</Pill>
        <Btn k={`home-open-manager-${g.key.host}-${g.key.box}`} onPress={() => dispatch({ type: "selectBox", key: g.key, shift: false, add: false })}>Open</Btn>
      </row>
    </col>
  );
}

/** One step of the first run. */
function Step(p: { n: string; title: string; body: string; done?: boolean; on: boolean; action?: Child }) {
  const done = p.done === true;
  return (
    <row w="full" gap={14} align="start" opacity={p.on || done ? 1 : 0.55}>
      <row w={26} h={26} radius={13} center fill={done ? "text" : p.on ? "accent" : "canvas"} border={done ? "text" : p.on ? "accent" : "border"} borderWidth={1}>
        <text size={11} weight={700} color={done || p.on ? "on-accent" : "text-secondary"}>{done ? "✓" : p.n}</text>
      </row>
      <col grow={1} minW={0} gap={4}>
        <text size={13} weight={600} color="text">{p.title}</text>
        <Para>{p.body}</Para>
        {p.action}
      </col>
    </row>
  );
}

function FirstRun({ m }: { m: HomeModel }) {
  const ready = m.harness !== undefined;
  const name = m.harness?.name ?? "it";
  return (
    <Body>
      <col w="full" maxW={580} gap={22} pt={40}>
        <col gap={6}>
          <text size={26} weight={600} color="text" role="heading" label="First, a harness">First, a harness</text>
          <Para>{FIRST_INTRO}</Para>
        </col>
        <Card pad={20} gap={18}>
          <Step n="1" title={ready ? `${name} is ready` : "Set up a harness"}
            body={ready ? "Signed in and checked. Signing in set it up for every box that runs it." : "Pick one, sign it in, and let Discobox check that it runs."}
            done={ready} on={!ready}
            action={ready ? undefined : <row pt={4}><Btn k="begin-agent" kind="primary" onPress={newManager}>Set up a harness</Btn></row>} />
          <Hairline />
          <Step n="2" title="Set up your first manager with it"
            body="A conversation with the harness, in a box of its own. It looks at a repository with you and proposes a manager; Discobox creates it, as you, when you confirm."
            on={ready}
            action={ready ? <row pt={4}><Btn k="begin-manager" kind="primary" onPress={newManager}>{`Start with ${name}`}</Btn></row> : undefined} />
        </Card>
      </col>
    </Body>
  );
}

export function home(_view: unknown, m: HomeModel) {
  if (m.state === "loading") {
    return <Body><col w="full" maxW={640} pt={40}><text {...T.caption}>Connecting to Discobox…</text></col></Body>;
  }
  if (m.state === "firstRun") return <FirstRun m={m} />;
  const ready = m.harness !== undefined;
  const unreadable = m.state === "unreadable";
  return (
    <Body>
      <col w="full" maxW={640} gap={16}>
        <HarnessStatus harness={m.harness} unreadable={unreadable} />
        <row gap={12} align="end" w="full" pt={6}>
          <col gap={6} grow={1}>
            <text size={26} weight={600} color="text" role="heading" label="Welcome back">Welcome back</text>
          </col>
          {!unreadable && <Btn k="home-new-manager" onPress={newManager}>{ready ? `Ask ${m.harness?.name ?? ""} for a manager` : "Set up a harness first"}</Btn>}
        </row>
        {m.managers.length > 0 && <col w="full" radius={12} fill="surface" border="border" borderWidth={1}>
          {m.managers.map((g, i) => <ManagerRow g={g} first={i === 0} />)}
        </col>}
        {m.needs > 0 && (
          <Card accent pad={14} gap={6}>
            <row gap={10} align="center">
              <Dot color="accent" />
              <text size={13} weight={600} color="text" grow={1}>{`${m.needs} ${m.needs === 1 ? "request needs" : "requests need"} you`}</text>
              <Btn k="home-inbox" onPress={() => dispatch({ type: "shellInbox" })}>Open inbox</Btn>
            </row>
          </Card>
        )}
        <Para>{MANAGER_HELP}</Para>
      </col>
    </Body>
  );
}
