// The Credentials page, the "How credentials work" explainer, the Inbox, and the two sheets:
// adding a credential (granting up front) and the approval moment (granting on demand).
import type { Child } from "@rune/ui";
import type { ApprovalModel, ManagerModel, PrototypeModel, SheetModel } from "../model";
import { Btn, C, Card, Check, CheckRow, Dot, Hairline, Label, Link, P, Pill, Radio, T, Tile, Toggle, VLine, go } from "./kit";
import { AGENT_REPOS, DURATIONS, accessRoute, accessText, accessVerb, ago, approvalTitle, computerName, expiresSoon, expiry, initials } from "./copy";

/** The manager being set up, or else the one showing. */
function managerName(m: PrototypeModel): string {
  return m.setup?.name ?? m.manager?.name ?? "the manager";
}

function repoOf(m: PrototypeModel): string {
  return m.setup?.repo ?? m.manager?.repo ?? "acme/terraform-provider-acme";
}

/** The manager a request belongs to; none while the onboarding agent is still setting it up. */
function ownerOf(m: PrototypeModel, a: ApprovalModel): ManagerModel | undefined {
  return a.manager !== undefined ? m.managers[a.manager] : undefined;
}

/** The name and repo a request speaks of: its manager's, or the one the agent is setting up. */
function ownerName(m: PrototypeModel, a: ApprovalModel): string {
  return ownerOf(m, a)?.name ?? a.boxName;
}

function ownerRepo(m: PrototypeModel, a: ApprovalModel): string {
  return a.manager === undefined ? m.agent?.repo ?? AGENT_REPOS[0] ?? "" : ownerOf(m, a)?.repo ?? "acme/terraform-provider-acme";
}

// ── Credentials page ────────────────────────────────────────────────────────────────────────

export function Credentials({ m }: { m: PrototypeModel }) {
  return (
    <col grow={1} minW={0} h="full" fill={C.window} px={40} pt={28} gap={18} scrollY>
      <row gap={12} align="end" w="full">
        <col gap={6} grow={1} minW={0}>
          <text {...T.display}>Credentials</text>
          <P style={T.bodySecondary}>{`Tokens on ${computerName(m)}, and which boxes may use them. Boxes only ever see stand-ins.`}</P>
        </col>
        <Link k="creds-explain" onPress={go({ op: "explain" })}>How credentials work</Link>
      </row>
      {m.approvals.map((a, i) => (
        <Card key={`cred-req-${i}`} accent pad={14} gap={8}>
          <row gap={10} align="center">
            <Dot color={C.accent} />
            <text {...T.headline} grow={1}>{approvalTitle(a, ownerName(m, a))}</text>
            <Btn k={`cred-review-${i}`} small onPress={go({ op: "review", id: a.id })}>Review</Btn>
          </row>
        </Card>
      ))}
      <col w="full" radius={12} border={C.line} borderWidth={1}>
        <row w="full" px={14} py={8} gap={14} fill={C.canvas}>
          <box w={28} /><text {...T.label} w={190}>CREDENTIAL</text><text {...T.label} grow={1}>USED BY · WHERE</text><text {...T.label} w={110}>EXPIRES</text>
        </row>
        {m.credentials.map((c) => {
          const holders = m.managers.filter((g) => g.github?.credential === c.name);
          const users = [...holders.map((g) => g.github?.share === true ? `${g.name} and the workers it starts` : g.name), ...c.usedBy];
          const soon = expiresSoon(c.expiresInHours);
          return (
            <col w="full">
              <Hairline />
              <row w="full" px={14} py={12} gap={14} align="center">
                <Tile>{c.name.startsWith("GitHub") ? "GH" : "TF"}</Tile>
                <col gap={2} w={190}>
                  <text {...T.headline}>{c.name}</text>
                  <text {...T.caption}>{c.source === "server" ? "Server · set by admin" : `Pasted ${c.added ?? "just now"}`}</text>
                </col>
                <col gap={2} grow={1} minW={0}>
                  <text {...T.callout} color={users.length > 0 ? C.ink : C.ink3} noWrap truncate>{users.length > 0 ? users.join(", ") : "Not in use"}</text>
                  <text {...T.mono} color={C.ink2} noWrap truncate>{c.route}</text>
                </col>
                <row w={110} gap={6} align="center">
                  <Dot size={6} color={soon ? C.accent : C.ink3} />
                  <text {...T.caption} color={soon ? C.accent : C.ink2}>{expiry(c.expiresInHours)}</text>
                </row>
              </row>
            </col>
          );
        })}
      </col>
      <P>Add a credential from a manager’s setup, or approve one when a box asks. (The prototype adds GitHub through setup.)</P>
    </col>
  );
}

// ── Explainer ───────────────────────────────────────────────────────────────────────────────

function FlowBox(p: { title: string; children?: Child; accent?: boolean; w: number }) {
  return (
    <col w={p.w} pad={14} gap={8} radius={12} fill={p.accent === true ? C.accentSoft : C.window}
      border={p.accent === true ? C.accentLine : C.lineStrong} borderWidth={1}>
      <Label>{p.title}</Label>
      {p.children}
    </col>
  );
}

function Arrow(p: { label: string }) {
  return (
    <col w={80} gap={4} center>
      <text {...T.caption} textAlign="center">{p.label}</text>
      <row w="full" align="center">
        <box grow={1} h={1.5} fill={C.ink} />
        <text size={12} color={C.ink}>▶</text>
      </row>
    </col>
  );
}

function Idea(p: { n: string; title: string; body: string; example?: string }) {
  return (
    <col grow={1} w={1} minW={0} gap={6} pad={14} radius={12} border={C.line} borderWidth={1} fill={C.window}>
      <row gap={8} align="center"><Tile size={22} accent>{p.n}</Tile><text {...T.headline}>{p.title}</text></row>
      <P>{p.body}</P>
      {p.example !== undefined && <text {...T.mono} color={C.ink2} w="full" wrap>{p.example}</text>}
    </col>
  );
}

export function Explainer({ m }: { m: PrototypeModel }) {
  const back = m.explainedFrom === "setup" ? "Back to setup" : m.explainedFrom === "manager" ? "Back to the manager" : "Back";
  return (
    <col grow={1} minW={0} h="full" fill={C.window} px={40} pt={24} pb={24} gap={18} scrollY>
      <row gap={8} align="center">
        <Btn k="explain-back" small onPress={go({ op: "nav", screen: m.explainedFrom })}>{`← ${back}`}</Btn>
      </row>
      <col gap={6} w="full">
        <text {...T.display}>Your boxes never hold your real tokens</text>
        <P style={T.bodySecondary}>A box gets a stand-in. When it calls a service you allowed, Discobox swaps in the real token on the way out. Anywhere else, the stand-in is useless.</P>
      </col>
      <row w="full" pad={18} align="center" justify="center" radius={14} fill={C.canvas} border={C.line} borderWidth={1}>
        <FlowBox title="Inside the box" w={230}>
          <text {...T.mono}>GH_TOKEN=dbx_sentinel_7f3a…</text>
          <text {...T.mono} color={C.ink2}>curl api.github.com/repos/…</text>
          <P>The agent uses it like a normal token.</P>
        </FlowBox>
        <Arrow label="request" />
        <FlowBox title="Discobox egress proxy" w={250} accent>
          <row gap={6} align="center"><Check on /><text {...T.callout}>Route allowed for this box?</text></row>
          <row gap={6} align="center"><Check on /><text {...T.callout}>Grant still valid?</text></row>
          <row gap={6} align="center"><Check on /><text {...T.callout}>Swap stand-in → real token</text></row>
        </FlowBox>
        <Arrow label="real token" />
        <col gap={10}>
          <FlowBox title="Allowed" w={200}><text {...T.mono} noWrap truncate>api.github.com/repos/acme/…</text></FlowBox>
          <FlowBox title="Anywhere else" w={200}><text {...T.mono} color={C.ink3} noWrap truncate>pastebin.com → stand-in only</text></FlowBox>
        </col>
      </row>
      <row gap={12} w="full" align="stretch">
        <Idea n="1" title="A stand-in, not the secret" body="The box sees a sentinel value. If an agent prints it, logs it or pastes it somewhere, nothing leaks." example="dbx_sentinel_7f3a…" />
        <Idea n="2" title="Routes decide where it works" body="Each credential lists the hosts, methods and paths it may be used for. Requests that don’t match go out without it." example="GET api.github.com/repos/acme/**" />
        <Idea n="3" title="Boxes ask, you decide" body="When a box needs access it doesn’t have, it asks, with a reason. Nothing is granted until you approve." />
      </row>
      <row gap={12} w="full" align="stretch">
        <Idea n="4" title="Managers can share, within limits" body="A manager may pass access on to the worker boxes it starts, only if you allowed sharing, and never more than it has." />
        <Idea n="5" title="Access runs out" body="Every grant has a lifetime, from 15 minutes to no expiry. When it ends, the box asks again. Revoke any time in Credentials." />
        <col grow={1} w={1} minW={0} gap={8} pad={14} radius={12} fill={C.canvas} border={C.line} borderWidth={1}>
          <text {...T.headline}>Where tokens come from</text>
          <P>• You paste one, when setting up or when a box asks.</P>
          <P>• One you saved earlier on this computer.</P>
          <P>• One your server admin configured.</P>
          <P color={C.ink3}>Agent sign-in (Claude, Codex) is separate: Settings → Harnesses.</P>
        </col>
      </row>
    </col>
  );
}

// ── Inbox ───────────────────────────────────────────────────────────────────────────────────

export function Inbox({ m }: { m: PrototypeModel }) {
  return (
    <col grow={1} minW={0} h="full" fill={C.window} px={40} pt={28} gap={18}>
      <col gap={6}>
        <text {...T.display}>Inbox</text>
        <P style={T.bodySecondary}>What your boxes are waiting on you for.</P>
      </col>
      {m.approvals.length === 0 && (
        <Card pad={20} gap={6} fill={C.canvas}>
          <text {...T.headline}>Nothing needs you</text>
          <P>When a box asks for access, the request shows up here, in the sidebar, and on its manager’s page.</P>
        </Card>
      )}
      <col gap={10} w="full">
        {m.approvals.map((a, i) => (
          <Card key={`inbox-${i}`} pad={14} gap={6} accent>
            <row gap={10} align="center">
              <Dot color={C.accent} />
              <col gap={2} grow={1} minW={0}>
                <text {...T.headline}>{approvalTitle(a, ownerName(m, a))}</text>
                <text {...T.caption}>{`${a.reason} · ${ago(a.age)}`}</text>
              </col>
              <Btn k={`inbox-review-${i}`} small kind="primary" onPress={go({ op: "review", id: a.id })}>Review</Btn>
            </row>
          </Card>
        ))}
      </col>
    </col>
  );
}

// ── Sheets ──────────────────────────────────────────────────────────────────────────────────

function SheetHeader(p: { tile: string; title: string; sub: string; trailing?: Child }) {
  return (
    <row w="full" px={24} pt={22} pb={16} gap={14} align="center">
      <Tile size={40}>{p.tile}</Tile>
      <col gap={3} grow={1} minW={0}>
        <text {...T.title}>{p.title}</text>
        <P>{p.sub}</P>
      </col>
      {p.trailing}
    </row>
  );
}

function SourceRow(p: { k: string; on: boolean; title: string; body: string; children?: Child; index: number }) {
  return (
    <col key={p.k} w="full" pad={12} gap={10} radius={10} fill={p.on ? C.canvas : C.window} border={p.on ? C.lineStrong : C.line} borderWidth={1}>
      <row w="full" gap={10} align="start" role="radio" label={p.title} selected={p.on} cursor="pointer" focusable onPress={go({ op: "setSource", index: p.index })}>
        <Radio on={p.on} />
        <col gap={2} grow={1} minW={0}>
          <text {...T.headline}>{p.title}</text>
          <P>{p.body}</P>
        </col>
      </row>
      {p.on && p.children}
    </col>
  );
}

function CredentialSheet({ s, m }: { s: Extract<SheetModel, { kind: "credential" }>; m: PrototypeModel }) {
  const clone = s.purpose === "clone";
  const factory = m.setup?.factory ?? "owner/factory";
  const saved = clone ? "GitHub · factory clone" : "GitHub · acme";
  return (
    <col w="full" fill={C.window} radius={12} clip>
      <SheetHeader tile="GH" title={clone ? "Add clone access" : "Add GitHub access"}
        sub={clone ? `So Discobox can clone ${factory} into ${managerName(m)}’s box. Read-only, this repo only.` : `For ${managerName(m)}. You choose where it works and for how long.`} />
      <Hairline />
      <col w="full" px={24} py={16} gap={16}>
        <col gap={8} w="full">
          <Label>1 · Where the token comes from</Label>
          <SourceRow k="src-paste" index={0} on={s.source === 0} title="Paste a token" body="A fine-grained GitHub token. It is stored by your Discobox computer, never inside a box.">
            <protoField field="token" placeholder="github_pat_… (any text works in the demo)" mono />
            <text {...T.caption}>{s.tokenOk ? `Checked · acme · saved as “${saved}”` : `Saved as “${saved}” so other boxes can ask for it later.`}</text>
          </SourceRow>
          <SourceRow k="src-saved" index={1} on={s.source === 1} title="Use one you saved" body="GitHub · personal (added Nov 12)." />
          <SourceRow k="src-server" index={2} on={s.source === 2} title="Use the server’s" body="Your Discobox server has a GitHub credential configured by its admin." />
        </col>
        <col gap={8} w="full">
          <Label>2 · Where it works</Label>
          <col w="full" radius={10} border={C.line} borderWidth={1} pad={12} gap={8} fill={C.canvas}>
            {clone
              ? <row gap={8} align="center"><Check on /><text {...T.callout}>{`Clone ${factory}`}</text><text {...T.caption}>· only this</text></row>
              : <col gap={8} w="full">
                <row gap={8} align="center"><Check on /><text {...T.callout}>Read this repo’s code, PRs and issues</text><text {...T.caption}>· always</text></row>
                <CheckRow k="scope-1" on={s.scopes[1] === true} label="Push branches and open pull requests" onPress={go({ op: "toggleScope", index: 1 })} />
                <CheckRow k="scope-2" on={s.scopes[2] === true} label="Review and approve pull requests" onPress={go({ op: "toggleScope", index: 2 })} />
              </col>}
            <Hairline />
            <text {...T.mono} color={C.ink2} noWrap truncate>{s.route}</text>
            {!clone && s.scopes[1] === true && <text {...T.mono} color={C.ink2} noWrap truncate>{`POST  github.com/${repoOf(m)}.git/git-receive-pack`}</text>}
          </col>
        </col>
        <col gap={8} w="full">
          <Label>3 · For how long</Label>
          <segmented name="proto-cred-duration" options={DURATIONS} selected={s.duration} onPick={({ index }) => go({ op: "setDuration", index })()} />
          <text {...T.caption}>{clone ? "Discobox clones it again when the box is rebuilt, so a longer grant saves asking." : "Then the manager asks again."}</text>
        </col>
        {!clone && (
          <col gap={6} w="full">
            <Label>4 · Sharing</Label>
            <Toggle k="cred-share" on={s.share} label="Its workers may use it, never more than you allowed here" onPress={go({ op: "toggleShare" })} />
          </col>
        )}
      </col>
      <Hairline />
      <row w="full" px={24} py={14} gap={10} align="center">
        <Link k="cred-sheet-explain" onPress={go({ op: "explain" })}>How credentials work</Link>
        <box grow={1} />
        <Btn k="cred-cancel" onPress={go({ op: "closeSheet" })}>Cancel</Btn>
        <Btn k="cred-save" kind="primary" disabled={!s.ready} onPress={go({ op: "saveCredential" })}>{clone ? "Add clone access" : "Add access"}</Btn>
      </row>
    </col>
  );
}

function Fact(p: { label: string; children?: Child }) {
  return (
    <row w="full" px={14} py={11} gap={14} align="start">
      <text {...T.calloutSecondary} w={110}>{p.label}</text>
      <col grow={1} minW={0} gap={4}>{p.children}</col>
    </row>
  );
}

function ApprovalSheet({ a, m }: { a: ApprovalModel; m: PrototypeModel }) {
  const owner = ownerOf(m, a);
  const manager = ownerName(m, a);
  const repo = ownerRepo(m, a);
  const boxes = a.access === "manageBoxes";
  const duration = DURATIONS[a.duration] ?? "";
  const asked = a.task !== undefined ? `started by ${manager}` : a.manager === undefined ? "while onboarding sets it up" : "while running “Assess the repo”";
  const means = [
    `${a.boxName} can ${accessVerb(a.access, repo)}, for ${duration}.`,
    a.delegated
      ? `It’s ${manager}’s access, passed on. It can never be more than ${manager} has.`
      : boxes ? "It can’t see, start or stop boxes it didn’t create."
        : a.access === "pushReview" ? "It can’t read other repos, or see your token." : "It can’t push code, read other repos, or see your token.",
    boxes ? "Deny, and it starts without workers: it reports, but can’t run jobs." : "Deny, and it carries on without it and tells you what it skipped.",
  ];
  const g = owner?.github;
  const has = a.delegated && g !== undefined
    ? [`${manager} holds ${g.credential}${g.share ? " · shared with its workers" : ""}`]
    : g !== undefined ? [g.credential] : ["Nothing yet"];
  return (
    <row w="full" fill={C.window} radius={12} clip>
      <col grow={1} minW={0}>
        <SheetHeader tile={initials(a.boxName)} title={approvalTitle(a, manager)} sub={`It asked ${ago(a.age)}, ${asked}.`} trailing={<Pill accent>Waiting for you</Pill>} />
        <col w="full" px={24} pb={6} gap={14}>
          <col w="full" pad={14} gap={4} radius={10} fill={C.canvas} border={C.line} borderWidth={1}>
            <Label>Its reason</Label>
            <text {...T.body} w="full" wrap>{`“${a.reason}”`}</text>
          </col>
          <col w="full" radius={10} border={C.line} borderWidth={1}>
            <Fact label="Credential"><text {...T.callout}>{a.delegated ? `${a.credential} · from ${manager}` : boxes ? `${a.credential} · issued by ${computerName(m)}` : a.credential}</text></Fact>
            <Hairline />
            <Fact label="Where it works">
              <text {...T.callout}>{accessText(a.access, repo)}</text>
              <text {...T.mono} color={C.ink2} noWrap truncate>{accessRoute(a.access, repo)}</text>
            </Fact>
            <Hairline />
            <Fact label="For how long">
              <segmented name="proto-approval-duration" options={DURATIONS} selected={a.duration} onPick={({ index }) => go({ op: "setDuration", index })()} />
            </Fact>
            <Hairline />
            <Fact label="Sharing">
              {a.delegated
                ? <text {...T.callout} color={C.ink2}>Already shared by its manager. It can’t pass this on.</text>
                : boxes ? <text {...T.callout} color={C.ink2}>Not shared. Its workers can’t start boxes.</text>
                : <Toggle k="approval-share" on={a.share} label="Let boxes it starts use this too" onPress={go({ op: "toggleShare" })} />}
            </Fact>
            <Hairline />
            <Fact label="The box gets"><text {...T.callout}>{boxes ? "A stand-in for a Discobox API token that only reaches its own boxes." : "A stand-in token. Your real token never enters the box."}</text></Fact>
          </col>
        </col>
        <row w="full" px={24} py={16} gap={10} align="center">
          <Btn k="approval-later" kind="ghost" onPress={go({ op: "closeSheet" })}>Later</Btn>
          <box grow={1} />
          <Btn k="approval-deny" onPress={go({ op: "deny" })}>Deny</Btn>
          <Btn k="approval-approve" kind="primary" onPress={go({ op: "approve" })}>{`Approve for ${duration}`}</Btn>
        </row>
      </col>
      <VLine />
      <col w={250} pad={20} gap={12}>
        <text {...T.headline}>What approving means</text>
        {means.map((t) => <P>{t}</P>)}
        <Hairline />
        <text {...T.headline}>Already has</text>
        {has.map((t) => <row gap={8} align="center"><Dot size={6} color={C.ink} /><text {...T.caption} color={C.ink}>{t}</text></row>)}
        <box grow={1} />
        <Link k="approval-explain" onPress={go({ op: "explain" })}>How credentials work →</Link>
      </col>
    </row>
  );
}

export function prototypeSheet(_view: unknown, m: PrototypeModel) {
  const s = m.sheet;
  if (s === undefined) return <col />;
  if (s.kind === "credential") return <CredentialSheet s={s} m={m} />;
  const a = m.approvals.find((x) => x.id === s.id);
  return a !== undefined ? <ApprovalSheet a={a} m={m} /> : <col />;
}
