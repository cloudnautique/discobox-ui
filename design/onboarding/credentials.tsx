// Credentials: granting one up front (add sheet), the explainer, the approval moment, and where
// credentials live afterwards.
import type { Child } from "@rune/ui";
import { Btn, C, Card, Check, Dot, Field, Hairline, Label, LinkText, P, Pill, Radio, Select, Sheet, Sidebar, T, Tile, Toggle, VLine, Window } from "./kit";

const NAV_CREDENTIALS = [
  { glyph: "H", title: "Home" },
  { glyph: "M", title: "Managers", count: "1" },
  { glyph: "I", title: "Inbox", count: "!2" },
  { glyph: "B", title: "Boxes", count: "4" },
  { glyph: "K", title: "Credentials", selected: true },
];

function SheetHeader(p: { tile: string; title: string; sub: string; trailing?: Child }) {
  return (
    <row px={24} pt={22} pb={16} gap={14} align="center">
      <Tile size={40}>{p.tile}</Tile>
      <col gap={3} grow={1} minW={0}>
        <text {...T.title}>{p.title}</text>
        <P>{p.sub}</P>
      </col>
      {p.trailing}
    </row>
  );
}

function OptionRow(p: { on: boolean; title: string; body: string; children?: Child }) {
  return (
    <col w="full" pad={12} gap={10} radius={10} fill={p.on ? C.canvas : C.window} border={p.on ? C.lineStrong : C.line} borderWidth={1}>
      <row gap={10} align="start">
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

// ── Add a credential (granting up front, from setup step 3) ─────────────────────────────────

export function credentialAdd() {
  return (
    <Sheet w={600}>
      <SheetHeader tile="GH" title="Add GitHub access" sub="For terraform-manager. You choose where it works and for how long." />
      <Hairline />
      <col px={24} py={18} gap={18}>
        <col gap={8} w="full">
          <Label>1 · Where the token comes from</Label>
          <OptionRow on title="Paste a token" body="A fine-grained GitHub token. It is stored by your Discobox computer, never inside a box.">
            <Field value="github_pat_11A•••••••••••••••••••••••" mono trailing="Checked · acme" />
            <text {...T.caption}>Save as “GitHub · acme” so other boxes can ask for it later.</text>
          </OptionRow>
          <OptionRow on={false} title="Use one you saved" body="GitHub · personal (added Nov 12), and 1 more." />
          <OptionRow on={false} title="Use the server's" body="Your Discobox server has a GitHub credential configured by its admin." />
        </col>
        <col gap={8} w="full">
          <row gap={8} align="center">
            <Label>2 · Where it works</Label>
            <box grow={1} />
            <LinkText>Edit routes</LinkText>
          </row>
          <col w="full" radius={10} border={C.line} borderWidth={1} pad={12} gap={8} fill={C.canvas}>
            <row gap={8} align="center"><Check on /><text {...T.callout}>Read this repo’s code, PRs and issues</text></row>
            <row gap={8} align="center"><Check on /><text {...T.callout}>Add labels and comments</text></row>
            <row gap={8} align="center"><Check on={false} /><text {...T.callout} color={C.ink2}>Push branches and open pull requests</text></row>
            <Hairline />
            <text {...T.mono} color={C.ink2}>GET          api.github.com/repos/acme/terraform-provider-acme/**</text>
            <text {...T.mono} color={C.ink2}>POST, PATCH  …/issues/**  …/labels/**</text>
          </col>
        </col>
        <row gap={16} w="full" align="start">
          <col gap={8} grow={1} w={1}>
            <Label>3 · For how long</Label>
            <Select value="30 days" />
            <text {...T.caption}>Then the manager asks again.</text>
          </col>
          <col gap={8} grow={1} w={1}>
            <Label>4 · Sharing</Label>
            <row gap={10} align="center" h={32}>
              <Toggle on />
              <text {...T.callout}>Its workers may use it</text>
            </row>
            <text {...T.caption}>Read-only, and never more than you allowed here.</text>
          </col>
        </row>
      </col>
      <Hairline />
      <row px={24} py={14} gap={10} align="center">
        <LinkText>How credentials work</LinkText>
        <box grow={1} />
        <Btn>Cancel</Btn>
        <Btn kind="primary">Add access</Btn>
      </row>
    </Sheet>
  );
}

// ── The explainer ───────────────────────────────────────────────────────────────────────────

function FlowBox(p: { title: string; children?: Child; accent?: boolean; w: number }) {
  return (
    <col w={p.w} pad={14} gap={8} radius={12} fill={p.accent === true ? C.accentSoft : C.window}
      border={p.accent === true ? C.accentLine : C.lineStrong} borderWidth={1}>
      <Label>{p.title}</Label>
      {p.children}
    </col>
  );
}

function Arrow(p: { label: string; dim?: boolean }) {
  return (
    <col w={96} gap={4} center>
      <text {...T.caption} color={p.dim === true ? C.ink3 : C.ink2} textAlign="center">{p.label}</text>
      <row w="full" align="center">
        <box grow={1} h={1.5} fill={p.dim === true ? C.lineStrong : C.ink} />
        <text size={12} color={p.dim === true ? C.lineStrong : C.ink}>▶</text>
      </row>
    </col>
  );
}

function Idea(p: { n: string; title: string; body: string; example?: string }) {
  return (
    <col grow={1} w={1} gap={6} pad={14} radius={12} border={C.line} borderWidth={1} fill={C.window}>
      <row gap={8} align="center"><Tile size={22} accent>{p.n}</Tile><text {...T.headline}>{p.title}</text></row>
      <P>{p.body}</P>
      {p.example !== undefined && <text {...T.mono} color={C.ink2} w="full" wrap>{p.example}</text>}
    </col>
  );
}

export function credentialsExplainer() {
  return (
    <Window title="Credentials">
      <Sidebar nav={NAV_CREDENTIALS} />
      <VLine />
      <col grow={1} minW={0} h="full" fill={C.window} px={44} pt={30} pb={24} gap={20} scrollY>
        <col gap={6}>
          <row gap={8} align="center"><text {...T.caption}>Credentials</text><text {...T.caption}>/</text><text {...T.caption} color={C.ink}>How credentials work</text></row>
          <text {...T.display}>Your boxes never hold your real tokens</text>
          <P style={T.bodySecondary}>A box gets a stand-in. When it calls a service you allowed, Discobox swaps in the real token on the way out. Anywhere else, the stand-in is useless.</P>
        </col>
        <row w="full" pad={20} gap={0} align="center" justify="center" radius={14} fill={C.canvas} border={C.line} borderWidth={1}>
          <FlowBox title="Inside the box" w={250}>
            <text {...T.mono}>GH_TOKEN=dbx_sentinel_7f3a…</text>
            <text {...T.mono} color={C.ink2}>curl api.github.com/repos/…</text>
            <P>The agent uses it like a normal token.</P>
          </FlowBox>
          <Arrow label="request" />
          <FlowBox title="Discobox egress proxy" w={270} accent>
            <row gap={6} align="center"><Check on /><text {...T.callout}>Route allowed for this box?</text></row>
            <row gap={6} align="center"><Check on /><text {...T.callout}>Grant still valid?</text></row>
            <row gap={6} align="center"><Check on /><text {...T.callout}>Swap stand-in → real token</text></row>
          </FlowBox>
          <Arrow label="real token" />
          <col gap={10}>
            <FlowBox title="Allowed" w={210}>
              <text {...T.mono}>api.github.com/repos/acme/…</text>
            </FlowBox>
            <FlowBox title="Anywhere else" w={210}>
              <text {...T.mono} color={C.ink3}>pastebin.com → stand-in only</text>
            </FlowBox>
          </col>
        </row>
        <row gap={12} w="full" align="stretch">
          <Idea n="1" title="A stand-in, not the secret"
            body="The box sees a sentinel value. If an agent prints it, logs it or pastes it somewhere, nothing leaks."
            example="dbx_sentinel_7f3a…" />
          <Idea n="2" title="Routes decide where it works"
            body="Each credential lists the hosts, methods and paths it may be used for. Requests that don't match go out without it."
            example="GET api.github.com/repos/acme/**" />
          <Idea n="3" title="Boxes ask, you decide"
            body="When a box needs access it doesn't have, it asks, with a reason. Nothing is granted until you approve." />
        </row>
        <row gap={12} w="full" align="stretch">
          <Idea n="4" title="Managers can share, within limits"
            body="A manager may pass access on to the worker boxes it starts, only if you allowed sharing, and never more than it has." />
          <Idea n="5" title="Access runs out"
            body="Every grant has a lifetime, from 15 minutes to no expiry. When it ends, the box asks again. Revoke any time here." />
          <col grow={1} w={1} gap={8} pad={14} radius={12} fill={C.canvas} border={C.line} borderWidth={1}>
            <text {...T.headline}>Where tokens come from</text>
            <row gap={8} align="start"><Dot size={6} color={C.ink2} /><P>You paste one, when setting up or when a box asks.</P></row>
            <row gap={8} align="start"><Dot size={6} color={C.ink2} /><P>One you saved earlier on this computer.</P></row>
            <row gap={8} align="start"><Dot size={6} color={C.ink2} /><P>One your server admin configured.</P></row>
            <P color={C.ink3}>Agent sign-in (Claude, Codex) is separate: Settings → Harnesses.</P>
          </col>
        </row>
      </col>
    </Window>
  );
}

// ── The approval moment ─────────────────────────────────────────────────────────────────────

function Fact(p: { label: string; children?: Child }) {
  return (
    <row w="full" px={14} py={11} gap={14} align="start">
      <text {...T.calloutSecondary} w={110}>{p.label}</text>
      <col grow={1} minW={0} gap={4}>{p.children}</col>
    </row>
  );
}

export function approvalMoment() {
  return (
    <Sheet w={860}>
      <row w="full">
        <col grow={1} minW={0}>
          <SheetHeader tile="tm" title="terraform-manager wants to use GitHub"
            sub="It asked 2 minutes ago, while running “Triage new issues”."
            trailing={<Pill accent>Waiting for you</Pill>} />
          <col px={24} pb={6} gap={14}>
            <col w="full" pad={14} gap={4} radius={10} fill={C.canvas} border={C.line} borderWidth={1}>
              <Label>Its reason</Label>
              <text {...T.body} w="full" wrap>“Add the needs-repro label to #1182 and #1190, and comment asking for a minimal config.”</text>
            </col>
            <col w="full" radius={10} border={C.line} borderWidth={1}>
              <Fact label="Credential">
                <Select value="GitHub · acme (saved Dec 4)" w={300} />
              </Fact>
              <Hairline />
              <Fact label="Where it works">
                <text {...T.callout}>Labels and comments on acme/terraform-provider-acme</text>
                <text {...T.mono} color={C.ink2}>POST, PATCH  api.github.com/repos/acme/…/issues/**</text>
                <LinkText>Change scope…</LinkText>
              </Fact>
              <Hairline />
              <Fact label="For how long">
                <Select value="8 hours" w={180} />
              </Fact>
              <Hairline />
              <Fact label="Sharing">
                <row gap={10} align="center"><Toggle on={false} /><text {...T.callout}>Let boxes it starts use this too</text></row>
              </Fact>
              <Hairline />
              <Fact label="The box gets">
                <text {...T.callout}>A stand-in token. Your real token never enters the box.</text>
              </Fact>
            </col>
          </col>
          <row px={24} py={16} gap={10} align="center">
            <Btn kind="ghost">Later</Btn>
            <box grow={1} />
            <Btn>Deny</Btn>
            <Btn kind="primary">Approve for 8 hours</Btn>
          </row>
        </col>
        <VLine />
        <col w={260} pad={20} gap={14}>
          <text {...T.headline}>What approving means</text>
          <P>terraform-manager can add labels and comments on this one repo, until 6:10 PM today.</P>
          <P>It can’t push code, read other repos, or see your token.</P>
          <P>Deny, and it carries on without it and tells you what it skipped.</P>
          <Hairline />
          <text {...T.headline}>It already has</text>
          <row gap={8} align="center"><Dot size={6} color={C.ink} /><text {...T.caption} color={C.ink}>GitHub read · 29 days left</text></row>
          <box grow={1} />
          <LinkText>How credentials work →</LinkText>
        </col>
      </row>
    </Sheet>
  );
}

// ── Where credentials live afterwards ───────────────────────────────────────────────────────

function CredRow(p: { tile: string; name: string; source: string; used: string; scope: string; expiry: string; warn?: boolean }) {
  return (
    <row w="full" px={14} py={12} gap={14} align="center">
      <Tile>{p.tile}</Tile>
      <col gap={2} w={210}>
        <text {...T.headline}>{p.name}</text>
        <text {...T.caption}>{p.source}</text>
      </col>
      <col gap={2} grow={1} minW={0}>
        <text {...T.callout} noWrap truncate>{p.used}</text>
        <text {...T.mono} color={C.ink2} noWrap truncate>{p.scope}</text>
      </col>
      <row w={120} gap={6} align="center">
        <Dot size={6} color={p.warn === true ? C.accent : C.ink3} />
        <text {...T.caption} color={p.warn === true ? C.accent : C.ink2}>{p.expiry}</text>
      </row>
      <icon size={12} color={C.ink3}>{"chevron-right" as const}</icon>
    </row>
  );
}

export function credentialsPage() {
  return (
    <Window title="Credentials">
      <Sidebar nav={NAV_CREDENTIALS} />
      <VLine />
      <col grow={1} minW={0} h="full" fill={C.window} px={44} pt={30} gap={20}>
        <row gap={12} align="end" w="full">
          <col gap={6} grow={1}>
            <text {...T.display}>Credentials</text>
            <P style={T.bodySecondary}>Tokens on studio-mac, and which boxes may use them. Boxes only ever see stand-ins.</P>
          </col>
          <LinkText>How credentials work</LinkText>
          <Btn kind="primary">Add credential</Btn>
        </row>
        <row gap={8}>
          <Pill accent>Requests · 1</Pill><Pill outline>All · 3</Pill><Pill outline>Expiring soon · 1</Pill>
        </row>
        <Card accent pad={14} gap={8}>
          <row gap={10} align="center">
            <Dot color={C.accent} />
            <text {...T.headline} grow={1}>worker-label-sync asks to use GitHub, shared by terraform-manager</text>
            <Btn small>Review</Btn>
          </row>
        </Card>
        <col w="full" radius={12} border={C.line} borderWidth={1}>
          <row w="full" px={14} py={8} gap={14} fill={C.canvas}>
            <box w={28} /><text {...T.label} w={210}>CREDENTIAL</text><text {...T.label} grow={1}>USED BY · WHERE</text><text {...T.label} w={120}>EXPIRES</text><box w={12} />
          </row>
          <Hairline />
          <CredRow tile="GH" name="GitHub · acme" source="Pasted Dec 4" used="terraform-manager, shared with 2 workers"
            scope="GET, POST, PATCH api.github.com/repos/acme/terraform-provider-acme/**" expiry="In 29 days" />
          <Hairline />
          <CredRow tile="GH" name="GitHub · personal" source="Pasted Nov 12" used="Not in use" scope="api.github.com/**" expiry="No expiry" />
          <Hairline />
          <CredRow tile="TF" name="Terraform Cloud" source="Server · set by admin" used="infra-live-box" scope="app.terraform.io/api/v2/**" expiry="In 6 hours" warn />
        </col>
      </col>
    </Window>
  );
}
