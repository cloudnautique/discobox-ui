// The manager's page: the first assessment (running, then the report), the no-repo manager,
// and the ongoing task view that evolves today's task rail and inbox.
import type { Child } from "@rune/ui";
import { Bar, Btn, C, Card, Dot, Field, Hairline, Label, LinkText, Meter, P, Pill, Sidebar, T, Tile, VLine, Window } from "./kit";
import type { NavItem } from "./kit";

const NAV: NavItem[] = [
  { glyph: "H", title: "Home" },
  { glyph: "M", title: "Managers", count: "1", selected: true },
  { glyph: "I", title: "Inbox" },
  { glyph: "B", title: "Boxes", count: "1" },
  { glyph: "K", title: "Credentials" },
];

function SideList(p: { title: string; children?: Child }) {
  return (
    <col gap={4} w="full">
      <row px={8} pt={6}><Label>{p.title}</Label></row>
      {p.children}
    </col>
  );
}

function SideItem(p: { title: string; sub: string; light: "attention" | "working" | "idle" | "done"; selected?: boolean; action?: string }) {
  const light = p.light === "attention" ? <Dot color={C.accent} /> : p.light === "working" ? <Dot ring color={C.ink} /> : p.light === "done" ? <Dot color={C.ink} /> : <Dot ring />;
  return (
    <row px={8} py={7} gap={9} align="center" radius={7} fill={p.selected === true ? C.window : C.sidebar}
      border={p.selected === true ? C.line : C.sidebar} borderWidth={1}>
      <row w={10} center>{light}</row>
      <col gap={1} grow={1} minW={0}>
        <text size={12.5} weight={500} color={C.ink} noWrap truncate>{p.title}</text>
        <text {...T.caption} noWrap truncate>{p.sub}</text>
      </col>
      {p.action !== undefined && <text size={11} weight={600} color={C.accent}>{p.action}</text>}
    </row>
  );
}

function ManagerHeader(p: { status: string; repo?: string; tab: number; accent?: boolean }) {
  const tabs = ["Overview", "Reports", "Jobs", "Terminal", "Files"];
  return (
    <col w="full">
      <row w="full" px={28} pt={20} pb={14} gap={14} align="center">
        <Tile dark size={40}>tm</Tile>
        <col gap={3} grow={1} minW={0}>
          <row gap={10} align="center">
            <text {...T.title}>terraform-manager</text>
            <Pill accent={p.accent === true}>{p.status}</Pill>
          </row>
          <text {...T.calloutSecondary}>{p.repo ?? "Watching acme/terraform-provider-acme · main · Claude"}</text>
        </col>
        <Btn small>Give it a job…</Btn>
        <Btn small>Open terminal</Btn>
      </row>
      <row px={28} gap={22} h={34} align="end">
        {tabs.map((t, i) => (
          <col gap={8}>
            <text size={12.5} weight={i === p.tab ? 600 : 400} color={i === p.tab ? C.ink : C.ink2}>{t}</text>
            <box w="full" h={2} fill={i === p.tab ? C.accent : C.window} />
          </col>
        ))}
      </row>
      <Hairline />
    </col>
  );
}

function ManagerSidebar(p: { selected: "manager" | "none"; inbox?: boolean; sub?: string }) {
  return (
    <Sidebar nav={NAV}>
      {p.inbox === true && (
        <SideList title="Needs you · 2">
          <SideItem title="Approve GitHub sharing" sub="worker-label-sync · 4 min" light="attention" action="Review" />
          <SideItem title="Close 6 stale issues?" sub="terraform-manager · 1 h" light="attention" action="Review" />
        </SideList>
      )}
      <SideList title="Managers">
        <SideItem title="terraform-manager" sub={p.sub ?? "acme/terraform-provider-acme"} light={p.sub !== undefined ? "idle" : "working"} selected={p.selected === "manager"} />
      </SideList>
      {p.inbox === true && (
        <SideList title="Working · 3">
          <SideItem title="Triage 4 new issues" sub="worker-triage · 12 min" light="working" />
          <SideItem title="Rebase #1174 on main" sub="worker-rebase · 3 min" light="working" />
          <SideItem title="Sync label colours" sub="worker-label-sync · waiting" light="attention" />
        </SideList>
      )}
    </Sidebar>
  );
}

// ── First assessment, in progress ───────────────────────────────────────────────────────────

function StepLine(p: { state: "done" | "now" | "next"; title: string; detail: string }) {
  return (
    <row w="full" gap={12} align="center" h={34}>
      <row w={20} center>
        {p.state === "done" ? <row w={18} h={18} radius={9} center fill={C.ink}><text size={10} weight={700} color={C.inverse}>✓</text></row>
          : p.state === "now" ? <spinner size={16} /> : <Dot ring size={12} />}
      </row>
      <text {...T.body} color={p.state === "next" ? C.ink3 : C.ink} grow={1}>{p.title}</text>
      <text {...T.caption}>{p.detail}</text>
    </row>
  );
}

export function assessmentRunning() {
  return (
    <Window>
      <ManagerSidebar selected="manager" />
      <VLine />
      <col grow={1} minW={0} h="full" fill={C.window}>
        <ManagerHeader status="Running first job" tab={0} accent />
        <row grow={1} minH={0} w="full" pad={28} gap={20} align="start">
          <col grow={1} minW={0} gap={16}>
            <Card gap={4} pad={20}>
              <row gap={10} align="center">
                <text {...T.title} grow={1}>Assessing acme/terraform-provider-acme</text>
                <text {...T.caption}>About 3 minutes left</text>
              </row>
              <P>You can leave this page. You’ll get a notification when the report is ready.</P>
              <box h={8} />
              <StepLine state="done" title="Clone the repository" detail="412 MB · 14 s" />
              <StepLine state="done" title="Read open pull requests" detail="14 found" />
              <StepLine state="now" title="Read open issues" detail="38 of 63" />
              <StepLine state="next" title="Look at how labels are used" detail="" />
              <StepLine state="next" title="Find what’s going stale" detail="" />
              <StepLine state="next" title="Write the report" detail="" />
            </Card>
            <Card gap={10} pad={16} fill={C.canvas}>
              <row gap={8} align="center"><Label>Live from the agent</Label><box grow={1} /><LinkText>Open terminal</LinkText></row>
              <col w="full" gap={7} pad={12} radius={8} fill={C.window} border={C.line} borderWidth={1}>
                <text {...T.mono} color={C.ink2}>› gh issue list --state open --limit 100 --json number,labels,updatedAt</text>
                <text {...T.mono} color={C.ink2}>› Reading #1190 “Provider panics on empty tags block”…</text>
                <text {...T.mono} color={C.ink3}>› 9 issues have no label; 4 mention the same panic</text>
              </col>
            </Card>
          </col>
          <col w={280} gap={12}>
            <Card gap={8} pad={14}>
              <text {...T.headline}>While you wait</text>
              <P>Its next job is “Triage new issues”, every day at 09:00. You can change it after reading the report.</P>
              <LinkText>Edit jobs</LinkText>
            </Card>
            <Card gap={8} pad={14}>
              <text {...T.headline}>Access in use</text>
              <row gap={8} align="center"><Dot size={6} color={C.ink} /><text {...T.caption} color={C.ink}>GitHub read · this repo · 30 days</text></row>
              <P>If it needs anything else, it will ask you here.</P>
            </Card>
          </col>
        </row>
      </col>
    </Window>
  );
}

// ── The payoff: the first report ────────────────────────────────────────────────────────────

function Metric(p: { value: string; title: string; detail: string; accent?: boolean }) {
  return (
    <col grow={1} w={1} gap={4} pad={16} radius={12} fill={p.accent === true ? C.accentSoft : C.window}
      border={p.accent === true ? C.accentLine : C.line} borderWidth={1}>
      <text {...T.number} color={p.accent === true ? C.accent : C.ink}>{p.value}</text>
      <text {...T.headline}>{p.title}</text>
      <text {...T.caption}>{p.detail}</text>
    </col>
  );
}

function ListRow(p: { lead: string; title: string; meta: string; tag?: string; accent?: boolean }) {
  return (
    <row w="full" px={14} py={9} gap={12} align="center">
      <text {...T.mono} color={C.ink2} w={48}>{p.lead}</text>
      <text {...T.callout} grow={1} minW={0} noWrap truncate>{p.title}</text>
      {p.tag !== undefined && <Pill accent={p.accent === true}>{p.tag}</Pill>}
      <text {...T.caption} w={120} textAlign="end">{p.meta}</text>
    </row>
  );
}

function LabelBar(p: { name: string; n: number; note?: string }) {
  return (
    <row w="full" gap={10} align="center" h={22}>
      <text {...T.callout} w={110} noWrap>{p.name}</text>
      <Meter value={p.n} max={24} width={180} />
      <text {...T.caption} color={C.ink} w={22}>{String(p.n)}</text>
      <text {...T.caption} grow={1} noWrap truncate>{p.note ?? ""}</text>
    </row>
  );
}

function Suggestion(p: { title: string; body: string; primary?: boolean }) {
  return (
    <col w="full" pad={14} gap={8} radius={10} fill={C.window} border={p.primary === true ? C.accentLine : C.line} borderWidth={1}>
      <text {...T.headline}>{p.title}</text>
      <P>{p.body}</P>
      <row gap={8}><Btn small kind={p.primary === true ? "primary" : "secondary"}>Make it a job</Btn><Btn small kind="ghost">Run once</Btn></row>
    </col>
  );
}

export function assessmentReport() {
  return (
    <Window>
      <ManagerSidebar selected="manager" />
      <VLine />
      <col grow={1} minW={0} h="full" fill={C.window}>
        <ManagerHeader status="Watching" tab={1} />
        <row grow={1} minH={0} w="full">
          <col grow={1} minW={0} h="full" px={28} pt={20} pb={20} gap={16} scrollY>
            <col gap={4}>
              <row gap={8} align="center"><Pill accent>First report</Pill><text {...T.caption}>Finished 2 min ago · took 4 min</text></row>
              <text {...T.display}>acme/terraform-provider-acme, at a glance</text>
              <P style={T.bodySecondary}>Reviews are the bottleneck: 5 of 14 pull requests have waited more than a week. Issues are mostly labelled, but 12 have none and “needs-triage” has become a parking lot.</P>
            </col>
            <row gap={12} w="full">
              <Metric value="14" title="Open pull requests" detail="5 waiting on review > 7 days" accent />
              <Metric value="63" title="Open issues" detail="8 opened this week" />
              <Metric value="27" title="Labels" detail="9 never used in a year" />
              <Metric value="21" title="Going stale" detail="No activity in 60+ days" />
            </row>
            <row gap={12} w="full" align="start">
              <col grow={1} w={1} gap={8}>
                <text {...T.headline}>Pull requests waiting on someone</text>
                <col w="full" radius={10} border={C.line} borderWidth={1}>
                  <ListRow lead="#1174" title="Add aws_acme_listener data source" tag="CI failing" meta="review · 12 d" accent />
                  <Hairline />
                  <ListRow lead="#1169" title="Support import for acme_bucket_policy" meta="review · 9 d" />
                  <Hairline />
                  <ListRow lead="#1161" title="Bump terraform-plugin-framework to 1.13" tag="Bot" meta="review · 8 d" />
                  <Hairline />
                  <ListRow lead="#1158" title="Fix drift on tags_all" meta="author · 21 d" />
                  <Hairline />
                  <row px={14} py={8}><LinkText>All 14 pull requests</LinkText></row>
                </col>
              </col>
              <col grow={1} w={1} gap={8}>
                <text {...T.headline}>How labels are used</text>
                <col w="full" radius={10} border={C.line} borderWidth={1} pad={14} gap={2}>
                  <LabelBar name="enhancement" n={22} />
                  <LabelBar name="bug" n={18} note="4 are the same panic" />
                  <LabelBar name="needs-triage" n={11} note="oldest 140 days" />
                  <LabelBar name="no label" n={12} note="mostly this month" />
                  <LabelBar name="good first issue" n={2} />
                  <box h={6} />
                  <P>“bug/crash” and “panic” overlap: 7 issues carry both. 9 labels haven’t been used in a year.</P>
                </col>
              </col>
            </row>
            <col gap={8} w="full">
              <text {...T.headline}>Going stale</text>
              <col w="full" radius={10} border={C.line} borderWidth={1}>
                <ListRow lead="#902" title="Document acme_vpc peering limits" tag="docs" meta="210 days" />
                <Hairline />
                <ListRow lead="#871" title="Provider ignores ACME_REGION when profile is set" tag="bug" meta="160 days" />
                <Hairline />
                <row px={14} py={8}><LinkText>All 21 stale items</LinkText></row>
              </col>
            </col>
          </col>
          <VLine />
          <col w={300} h="full" pad={20} gap={12} fill={C.canvas}>
            <text {...T.headline}>What next?</text>
            <P>Suggested from this report. Each becomes one of the manager’s jobs.</P>
            <Suggestion primary title="Nudge reviews over 7 days" body="Pings the requested reviewers on Mondays and Thursdays." />
            <Suggestion title="Triage new issues daily" body="Labels and asks for repro details. Already planned." />
            <Suggestion title="Clean up stale issues" body="Weekly. Proposes closes and asks you first." />
            <box grow={1} />
            <Field placeholder="Ask terraform-manager about this report…" />
          </col>
        </row>
      </col>
    </Window>
  );
}

// ── Path 1: a manager without a repo ────────────────────────────────────────────────────────

export function noRepoManager() {
  return (
    <Window>
      <ManagerSidebar selected="manager" sub="No repository yet" />
      <VLine />
      <col grow={1} minW={0} h="full" fill={C.window}>
        <ManagerHeader status="Idle" repo="No repository yet · Claude" tab={0} />
        <col grow={1} minH={0} w="full" center>
          <col w={560} gap={18}>
            <col gap={6}>
              <text {...T.title}>Give it a repo when you’re ready</text>
              <P style={T.bodySecondary}>terraform-manager is running but isn’t watching anything. Add a repository and its first job reads it and reports back.</P>
            </col>
            <row gap={8} w="full">
              <box grow={1}><Field placeholder="owner/repository or Git URL" /></box>
              <Btn kind="primary">Add repo</Btn>
            </row>
            <Hairline />
            <col gap={8}>
              <text {...T.headline}>Meanwhile, it can still help</text>
              <P>Give it a one-off job. It works in its own box, and asks before it uses any credential.</P>
              <Field placeholder="e.g. “Draft a CONTRIBUTING.md for a Terraform provider”" />
              <row gap={8}><Pill outline>Explain a codebase from a URL</Pill><Pill outline>Write a release checklist</Pill></row>
            </col>
          </col>
        </col>
      </col>
    </Window>
  );
}

// ── Ongoing: the task view ──────────────────────────────────────────────────────────────────

function TaskCard(p: { title: string; box: string; state: string; light: "working" | "attention" | "done"; issue?: string; action?: string }) {
  return (
    <col w="full" pad={12} gap={6} radius={10} fill={C.window} border={p.light === "attention" ? C.accentLine : C.line} borderWidth={1}>
      <row gap={8} align="center">
        {p.light === "attention" ? <Dot color={C.accent} /> : p.light === "done" ? <Dot color={C.ink} /> : <spinner size={12} />}
        <text {...T.headline} grow={1} minW={0} noWrap truncate>{p.title}</text>
      </row>
      <row gap={8} align="center">
        <text {...T.caption} grow={1}>{`${p.box} · ${p.state}`}</text>
        {p.issue !== undefined && <LinkText>{p.issue}</LinkText>}
      </row>
      {p.action !== undefined && <row><Btn small kind="primary">{p.action}</Btn></row>}
    </col>
  );
}

function JobRow(p: { title: string; when: string; last: string }) {
  return (
    <row w="full" px={14} py={11} gap={12} align="center">
      <col gap={2} grow={1} minW={0}>
        <text {...T.headline}>{p.title}</text>
        <text {...T.caption}>{p.last}</text>
      </col>
      <Pill outline>{p.when}</Pill>
      <Btn small kind="ghost">Run now</Btn>
    </row>
  );
}

export function taskView() {
  return (
    <Window>
      <ManagerSidebar selected="manager" inbox />
      <VLine />
      <col grow={1} minW={0} h="full" fill={C.window}>
        <ManagerHeader status="Watching" tab={0} />
        <row grow={1} minH={0} w="full">
          <col grow={1} minW={0} h="full" px={28} pt={20} gap={18}>
            <Card accent pad={14} gap={6}>
              <row gap={10} align="center">
                <Dot color={C.accent} />
                <text {...T.headline} grow={1}>worker-label-sync is waiting for you</text>
                <Btn small kind="primary">Review</Btn>
              </row>
              <P>It wants terraform-manager’s GitHub access, shared, to recolour 9 labels. Until you answer, that task is paused. The others carry on.</P>
            </Card>
            <col gap={8} w="full">
              <row gap={8} align="center"><text {...T.headline} grow={1}>Jobs</text><LinkText>Add a job</LinkText></row>
              <col w="full" radius={10} border={C.line} borderWidth={1}>
                <JobRow title="Triage new issues" when="Daily · 09:00" last="Ran today 09:00 · labelled 4, asked for details on 2" />
                <Hairline />
                <JobRow title="Nudge reviews over 7 days" when="Mon, Thu" last="Next: Thursday · from the first report" />
                <Hairline />
                <JobRow title="Clean up stale issues" when="Weekly" last="Last run proposed 6 closes · waiting for you" />
              </col>
            </col>
            <col gap={8} w="full">
              <row gap={8} align="center"><text {...T.headline} grow={1}>Latest report</text><LinkText>All reports</LinkText></row>
              <Card pad={14} gap={6}>
                <row gap={8} align="center"><text {...T.headline} grow={1}>Daily triage · today</text><text {...T.caption}>09:06</text></row>
                <P>4 new issues: 2 bugs (one duplicate of #1190), 1 feature request, 1 question. 11 → 7 left in needs-triage.</P>
              </Card>
            </col>
            <col gap={6} w="full">
              <Label>Activity</Label>
              {[
                ["09:06", "Finished “Triage new issues” · 4 labelled"],
                ["09:02", "Started worker-rebase for #1174"],
                ["08:55", "GitHub access shared with worker-triage (read)"],
              ].map(([t, what]) => (
                <row gap={12} align="center" h={22}>
                  <text {...T.caption} w={40}>{t ?? ""}</text>
                  <text {...T.callout} color={C.ink2}>{what ?? ""}</text>
                </row>
              ))}
            </col>
          </col>
          <VLine />
          <col w={330} h="full" pad={16} gap={10} fill={C.sidebar}>
            <row gap={8} align="center">
              <text {...T.headline} grow={1}>Tasks · 4</text>
              <Btn small>Services</Btn>
            </row>
            <TaskCard title="Sync label colours" box="worker-label-sync" state="needs approval" light="attention" action="Review approvals (1)" />
            <TaskCard title="Triage 4 new issues" box="worker-triage" state="12 min" light="working" issue="Issue #1193" />
            <TaskCard title="Rebase #1174 on main" box="worker-rebase" state="3 min" light="working" issue="PR #1174" />
            <TaskCard title="First assessment" box="terraform-manager" state="done yesterday" light="done" />
            <box grow={1} />
            <col w="full" pad={12} gap={6} radius={10} fill={C.window} border={C.line} borderWidth={1}>
              <Label>Shared access</Label>
              <row gap={8} align="center"><Bar w={8} h={8} dark /><text {...T.caption} color={C.ink} grow={1}>GitHub read → 2 workers</text><LinkText>Manage</LinkText></row>
            </col>
          </col>
        </row>
      </col>
    </Window>
  );
}
