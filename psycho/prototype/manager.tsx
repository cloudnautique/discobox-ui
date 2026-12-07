// The manager's page: header and tabs, the first assessment, the first report, the no-repo
// state, and the ongoing task view (task rail and inbox, evolved).
import type { ApprovalModel, ManagerModel, PrototypeModel } from "../model";
import { Btn, C, Card, Dot, Hairline, Label, Light, Link, Meter, P, Pill, T, Tile, VLine, go } from "./kit";
import {
  DURATIONS, RECENT, STEPS, SUGGESTIONS, accessVerb, activityText, agentLog, ago, grantText, initials, jobStatus, jobTitle,
  jobWhen, managerStatus, managerSubtitle, stepDetail, stepState, taskSub,
} from "./copy";

const TABS = ["Overview", "Reports", "Jobs", "Terminal", "Files"];

function Header({ g }: { g: ManagerModel }) {
  const [status, attention] = managerStatus(g);
  return (
    <col w="full">
      <row w="full" px={28} pt={18} pb={12} gap={14} align="center">
        <Tile dark size={40}>{initials(g.name)}</Tile>
        <col gap={3} grow={1} minW={0}>
          <row gap={10} align="center">
            <text {...T.title}>{g.name}</text>
            <Pill accent={attention}>{status}</Pill>
          </row>
          <text {...T.calloutSecondary}>{managerSubtitle(g)}</text>
        </col>
        <row gap={8}>
          {g.tab !== 3 && <Btn k="mgr-terminal" small onPress={go({ op: "setTab", tab: 3 })}>Open terminal</Btn>}
          <Btn k="mgr-boxes" small kind="ghost" onPress={go({ op: "openManagerBox" })}>Open its box</Btn>
        </row>
      </row>
      <row px={28} gap={22} h={34} align="end">
        {TABS.map((t, i) => (
          <col key={`tab-${i}`} gap={8} role="tab" label={t} selected={i === g.tab} cursor="pointer" focusable onPress={go({ op: "setTab", tab: i })}>
            <text size={12.5} weight={i === g.tab ? 600 : 400} color={i === g.tab ? C.ink : C.ink2}>{t}</text>
            <box w="full" h={2} fill={i === g.tab ? C.accent : C.window} />
          </col>
        ))}
      </row>
      <Hairline />
    </col>
  );
}

// ── First assessment ────────────────────────────────────────────────────────────────────────

function Assessment({ g, m }: { g: ManagerModel; m: PrototypeModel }) {
  const a = g.assessment;
  if (a === undefined) return null;
  const next = g.jobs[0];
  return (
    <row w="full" gap={20} align="start">
      <col grow={1} minW={0} gap={16}>
        <Waiting g={g} m={m} />
        <Card gap={4} pad={20}>
          <row gap={10} align="center">
            <text {...T.title} grow={1}>{`Assessing ${g.repo ?? ""}`}</text>
            <text {...T.caption}>{a.waiting ? "Paused" : `About ${a.secondsLeft} s left`}</text>
          </row>
          <P>You can leave this page. The report opens here when it’s ready.</P>
          <box h={8} />
          {STEPS.map((title, i) => ({ title, i, state: stepState(i, a) })).map((st) => (
            <row w="full" gap={12} align="center" h={34}>
              <row w={20} center>
                {st.state === "done" ? <row w={18} h={18} radius={9} center fill={C.ink}><text size={10} weight={700} color={C.inverse}>✓</text></row>
                  : st.state === "now" ? <spinner size={16} />
                    : st.state === "waiting" ? <Dot color={C.accent} size={12} />
                      : <Dot ring size={12} />}
              </row>
              <text {...T.body} color={st.state === "next" || st.state === "skipped" ? C.ink3 : C.ink} grow={1}>{st.title}</text>
              <text {...T.caption} color={st.state === "waiting" ? C.accent : C.ink2}>{stepDetail(st.i, st.state, a.percent)}</text>
            </row>
          ))}
        </Card>
        <Card gap={10} pad={16} fill={C.canvas}>
          <row gap={8} align="center"><Label>Live from the agent</Label><box grow={1} /><Link k="assess-terminal" onPress={go({ op: "setTab", tab: 3 })}>Open terminal</Link></row>
          <col w="full" gap={7} pad={12} radius={8} fill={C.window} border={C.line} borderWidth={1}>
            {agentLog(a.step, a.waiting).map((line) => <text {...T.mono} color={C.ink2} noWrap truncate>{line}</text>)}
          </col>
        </Card>
      </col>
      <col w={270} gap={12}>
        <Card gap={8} pad={14}>
          <text {...T.headline}>While you wait</text>
          <P>{next !== undefined ? `Its next job is “${jobTitle(next)}”. You can change it after reading the report.` : "Add jobs after reading the report."}</P>
        </Card>
        <Card gap={8} pad={14}>
          <text {...T.headline}>Access in use</text>
          {g.github !== undefined
            ? <row gap={8} align="center"><Dot size={6} color={C.ink} /><text {...T.caption} color={C.ink}>{`${g.github.credential} · this repo · ${grantText(g.github)}`}</text></row>
            : <text {...T.caption}>None yet</text>}
          <P>If it needs anything else, it will ask you here.</P>
        </Card>
      </col>
    </row>
  );
}

function Waiting({ g, m }: { g: ManagerModel; m: PrototypeModel }) {
  const a: ApprovalModel | undefined = m.approvals.find((x) => x.manager === m.current);
  if (a === undefined) return null;
  const body = a.delegated
    ? `It wants ${g.name}’s GitHub access, shared, to ${accessVerb(a.access, g.repo ?? "")}. Until you answer, that task is paused. The others carry on.`
    : "It needs GitHub to read pull requests and issues. The assessment is paused until you answer.";
  return (
    <Card accent pad={14} gap={6}>
      <row gap={10} align="center">
        <Dot color={C.accent} />
        <text {...T.headline} grow={1}>{`${a.boxName} is waiting for you`}</text>
        <Btn k={`banner-review-${a.id}`} small kind="primary" onPress={go({ op: "review", id: a.id })}>Review</Btn>
      </row>
      <P>{body}</P>
    </Card>
  );
}

// ── The first report ────────────────────────────────────────────────────────────────────────

function Metric(p: { value: string; title: string; detail: string; accent?: boolean }) {
  return (
    <col grow={1} w={1} minW={0} gap={4} pad={14} radius={12} fill={p.accent === true ? C.accentSoft : C.window}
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
      <text {...T.caption} w={90} textAlign="end">{p.meta}</text>
    </row>
  );
}

function LabelBar(p: { name: string; n: number; note?: string }) {
  return (
    <col w="full" gap={2}>
      <row w="full" gap={10} align="center" h={22}>
        <text {...T.callout} w={110} noWrap>{p.name}</text>
        <Meter value={p.n} max={24} width={140} />
        <text {...T.caption} color={C.ink} w={22}>{String(p.n)}</text>
      </row>
      {p.note !== undefined && <row pl={120}><text {...T.caption} noWrap>{p.note}</text></row>}
    </col>
  );
}

function Report({ g }: { g: ManagerModel }) {
  const r = g.report;
  if (r === undefined) {
    return (
      <Card pad={20} gap={6}>
        <text {...T.headline}>No reports yet</text>
        <P>{g.repo === undefined ? "Add a repository and the first assessment writes one." : "The first assessment is still running."}</P>
      </Card>
    );
  }
  return (
    <row w="full" gap={20} align="start">
      <col grow={1} minW={0} gap={16}>
        <col gap={4} w="full">
          <row gap={8} align="center"><Pill accent>First report</Pill><text {...T.caption}>{`Finished ${ago(r.age)}`}</text></row>
          <text {...T.display}>{`${g.repo ?? ""}, at a glance`}</text>
          <P style={T.bodySecondary}>{r.limited
            ? "Without GitHub access this report covers the code only: labels and staleness from the clone. Approve GitHub to see pull requests and issues."
            : "Reviews are the bottleneck: 5 of 14 pull requests have waited more than a week. Issues are mostly labelled, but 12 have none and “needs-triage” has become a parking lot."}</P>
        </col>
        <row gap={12} w="full">
          <Metric value={r.limited ? "—" : "14"} title="Open pull requests" detail={r.limited ? "Needs GitHub" : "5 waiting on review > 7 days"} accent={!r.limited} />
          <Metric value={r.limited ? "—" : "63"} title="Open issues" detail={r.limited ? "Needs GitHub" : "8 opened this week"} />
          <Metric value="27" title="Labels" detail="9 never used in a year" />
          <Metric value="21" title="Going stale" detail="No activity in 60+ days" />
        </row>
        <row gap={12} w="full" align="start">
          <col grow={1} w={1} minW={0} gap={8}>
            <text {...T.headline}>Pull requests waiting on someone</text>
            <col w="full" radius={10} border={C.line} borderWidth={1}>
              {r.limited ? <row pad={14}><P>Needs GitHub access.</P></row> : <col w="full">
                <ListRow lead="#1174" title="Add aws_acme_listener data source" tag="CI failing" meta="review · 12 d" accent />
                <Hairline />
                <ListRow lead="#1169" title="Support import for acme_bucket_policy" meta="review · 9 d" />
                <Hairline />
                <ListRow lead="#1161" title="Bump terraform-plugin-framework to 1.13" meta="review · 8 d" />
                <Hairline />
                <ListRow lead="#1158" title="Fix drift on tags_all" meta="author · 21 d" />
              </col>}
            </col>
          </col>
          <col grow={1} w={1} minW={0} gap={8}>
            <text {...T.headline}>How labels are used</text>
            <col w="full" radius={10} border={C.line} borderWidth={1} pad={14} gap={2}>
              <LabelBar name="enhancement" n={22} />
              <LabelBar name="bug" n={18} note="4 are the same panic" />
              <LabelBar name="needs-triage" n={11} note="oldest 140 days" />
              <LabelBar name="no label" n={12} note="mostly this month" />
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
          </col>
        </col>
      </col>
      <col w={270} gap={12}>
        <text {...T.headline}>What next?</text>
        <P>Suggested from this report. Each becomes one of the manager’s jobs.</P>
        {SUGGESTIONS.map(([title, body], i) => {
          const made = g.jobs.some((j) => j.kind === "suggested" && j.index === i);
          return (
            <col w="full" pad={14} gap={8} radius={10} fill={C.window} border={i === 0 && !made ? C.accentLine : C.line} borderWidth={1}>
              <text {...T.headline}>{title ?? ""}</text>
              <P>{body ?? ""}</P>
              <row gap={8} align="center">
                {made
                  ? <row gap={6} align="center"><Dot color={C.ink} size={6} /><text {...T.caption} color={C.ink}>Added to Jobs</text></row>
                  : <Btn k={`make-job-${i}`} small kind={i === 0 ? "primary" : "secondary"} onPress={go({ op: "makeJob", index: i })}>Make it a job</Btn>}
              </row>
            </col>
          );
        })}
      </col>
    </row>
  );
}

// ── Without a repo ──────────────────────────────────────────────────────────────────────────

function NoRepo({ g }: { g: ManagerModel }) {
  return (
    <col w="full" pt={40} center>
      <col w={560} gap={18}>
        <col gap={6} w="full">
          <text {...T.title}>Give it a repo when you’re ready</text>
          <P style={T.bodySecondary}>{`${g.name} is running but isn’t watching anything. Add a repository and its first job reads it and reports back.`}</P>
        </col>
        <row gap={8} w="full" align="center">
          <col grow={1} minW={0}><protoField field="repo" placeholder="owner/repository or Git URL" /></col>
          <Btn k="add-repo" kind="primary" onPress={go({ op: "addRepo" })}>Add repo</Btn>
        </row>
        <row gap={8} wrap>
          {RECENT.slice(0, 2).map((r, i) => (
            <row key={`norepo-recent-${i}`} h={22} px={9} center radius={11} fill={C.window} border={C.line} borderWidth={1}
              cursor="pointer" hover={C.hover} role="button" label={r} onPress={go({ op: "pickRecent", repo: r })}>
              <text size={11} color={C.ink2}>{r}</text>
            </row>
          ))}
        </row>
        <Hairline />
        <col gap={8} w="full">
          <text {...T.headline}>Meanwhile, it can still help</text>
          <P>Give it a one-off job. It works in its own box, and asks before it uses any credential. (Not wired in the prototype.)</P>
          <row gap={8}><Pill outline>Explain a codebase from a URL</Pill><Pill outline>Write a release checklist</Pill></row>
        </col>
      </col>
    </col>
  );
}

// ── Ongoing: the task view ──────────────────────────────────────────────────────────────────

function Jobs({ g }: { g: ManagerModel }) {
  return (
    <col gap={8} w="full">
      <row gap={8} align="center"><text {...T.headline} grow={1}>Jobs</text><text {...T.caption}>Make more from the report’s suggestions</text></row>
      <col w="full" radius={10} border={C.line} borderWidth={1}>
        {g.jobs.length === 0 && <row pad={14}><P>No jobs yet.</P></row>}
        {g.jobs.map((j, i) => (
          <col w="full">
            {i > 0 && <Hairline />}
            <row w="full" px={14} py={11} gap={12} align="center">
              <col gap={2} grow={1} minW={0}>
                <text {...T.headline}>{jobTitle(j)}</text>
                <text {...T.caption}>{jobStatus(j, g)}</text>
              </col>
              <Pill outline>{jobWhen(j)}</Pill>
            </row>
          </col>
        ))}
      </col>
    </col>
  );
}

function Overview({ g, m }: { g: ManagerModel; m: PrototypeModel }) {
  const r = g.report;
  return (
    <col w="full" gap={18}>
      <Waiting g={g} m={m} />
      <Jobs g={g} />
      <col gap={8} w="full">
        <row gap={8} align="center"><text {...T.headline} grow={1}>Latest report</text><Link k="all-reports" onPress={go({ op: "setTab", tab: 1 })}>Open report</Link></row>
        <Card pad={14} gap={6}>
          <row gap={8} align="center"><text {...T.headline} grow={1}>First assessment</text><text {...T.caption}>{r !== undefined ? `Finished ${ago(r.age)}` : ""}</text></row>
          <P>{r?.limited === true ? "Code-only: pull requests and issues need GitHub." : "5 of 14 PRs wait on review > 7 days · 12 issues have no label · 21 items going stale."}</P>
        </Card>
      </col>
      <col gap={6} w="full">
        <Label>Activity</Label>
        {g.activity.slice(0, 6).map((a) => (
          <row gap={12} align="center" h={22}>
            <text {...T.caption} w={70}>{ago(a.age)}</text>
            <text {...T.callout} color={C.ink2} noWrap truncate>{activityText(a.what, g.repo ?? "")}</text>
          </row>
        ))}
      </col>
    </col>
  );
}

function Rail({ g, m }: { g: ManagerModel; m: PrototypeModel }) {
  const tasks = g.tasks.map((t, i) => ({ t, i, review: m.approvals.find((a) => a.manager === m.current && a.task === i) })).reverse();
  const shared = g.activity.flatMap((a) =>
    a.what.kind === "answered" && a.what.approved && a.what.access === "editLabels" ? [`GitHub labels → ${a.what.boxName}`] : []);
  return (
    <col w={310} h="full" pad={16} gap={10} fill={C.sidebar}>
      <row gap={8} align="center">
        <text {...T.headline} grow={1}>{`Tasks · ${g.tasks.length}`}</text>
      </row>
      {g.tasks.length === 0 && <P>Workers the manager starts show up here.</P>}
      <col gap={10} grow={1} minH={0} scrollY>
        {tasks.map(({ t, i, review }) => (
          <col key={`task-${i}`} w="full" pad={12} gap={6} radius={10} fill={C.window} border={t.state === "waiting" ? C.accentLine : C.line} borderWidth={1}>
            <row gap={8} align="center">
              <Light state={t.state === "denied" ? "idle" : t.state} />
              <text {...T.headline} grow={1} minW={0} noWrap truncate color={t.state === "denied" ? C.ink3 : C.ink}>{t.title}</text>
            </row>
            <row gap={8} align="center">
              <text {...T.caption} grow={1} minW={0} noWrap truncate>{taskSub(t)}</text>
              {t.link !== "" && <text size={12} weight={500} color={C.accent}>{t.link}</text>}
            </row>
            <row gap={10} align="center">
              <Link k={`task-open-${i}`} onPress={go({ op: "openTask", manager: m.current, index: i })}>Open box →</Link>
            </row>
            {review !== undefined && (
              <row><Btn k={`task-review-${i}`} small kind="primary" onPress={go({ op: "review", id: review.id })}>Review approvals (1)</Btn></row>
            )}
          </col>
        ))}
      </col>
      <col w="full" pad={12} gap={6} radius={10} fill={C.window} border={C.line} borderWidth={1}>
        <Label>Access</Label>
        <text {...T.caption} color={C.ink}>{g.boxes ? "Discobox API · its own worker boxes" : "No Discobox API: it can’t start workers"}</text>
        {g.github !== undefined
          ? <text {...T.caption} color={C.ink}>{`Holds ${g.github.credential} · ${DURATIONS[g.github.duration] ?? ""}`}</text>
          : <text {...T.caption} color={C.ink}>Holds nothing yet</text>}
        {g.github?.share === true && shared.length === 0 && <text {...T.caption}>Its workers may ask for it. None has yet.</text>}
        {g.github !== undefined && !g.github.share && <text {...T.caption}>Not shared with its workers.</text>}
        {shared.map((x) => <text {...T.caption} color={C.ink}>{`Shared: ${x}`}</text>)}
      </col>
    </col>
  );
}

/** Over a live tab: whose terminal or files these are, since the pane under it is the box's own. */
function LiveBar({ g }: { g: ManagerModel }) {
  return (
    <row w="full" px={28} py={8} gap={10} align="center" fill={C.canvas}>
      <Dot color={C.ink} size={6} />
      <text {...T.caption} color={C.ink} grow={1} noWrap truncate>{g.tab === 3
        ? `${g.name}’s agent session. Type to talk to it; shell tabs open beside it.`
        : `${g.name}’s workspace files.`}</text>
    </row>
  );
}

export function Manager({ m }: { m: PrototypeModel }) {
  const g = m.manager;
  if (g === undefined) return <col grow={1} />;
  if (g.tab >= 3) {
    // Terminal and Files: Rust puts the box's live pane under this.
    return (
      <col w="full" fill={C.window}>
        <Header g={g} />
        <LiveBar g={g} />
        <Hairline />
      </col>
    );
  }
  const body = g.tab === 1 ? <Report g={g} />
    : g.tab === 2 ? <Jobs g={g} />
      : g.repo === undefined ? <NoRepo g={g} />
            : g.assessment !== undefined ? <Assessment g={g} m={m} />
              : <Overview g={g} m={m} />;
  const rail = g.tab === 0 && g.repo !== undefined && g.assessment === undefined;
  return (
    <col grow={1} minW={0} h="full" fill={C.window}>
      <Header g={g} />
      <row grow={1} minH={0} w="full">
        <col grow={1} minW={0} h="full" px={28} pt={20} pb={20} gap={16} scrollY>{body}</col>
        {rail && <VLine />}
        {rail && <Rail g={g} m={m} />}
      </row>
    </col>
  );
}
