// A manager's Overview, Reports and Jobs pages (docs/design/new-shell/SPEC.md §4), drawn from
// src/ui/psycho/managers.rs. Reports and Jobs read files in the manager's box, which comes with
// slice 8: until then they say they are empty. Copy is verbatim from the prototype's manager.tsx.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { JobRow, ManagerPageModel, Need, ReportRow, WorkerRow } from "../model";
import { Dot, Hairline, Light, boxAttention, boxRunning } from "../shell/kit";
import { T } from "../kit/text";
import { Button, Link } from "../kit/buttons";

const JOBS_HELP = "Jobs are the manager’s own. It wakes itself in its box, does the job, writes a report there, and sets its next wake.";

function Card(p: { children?: Child; hot?: boolean; pad?: number; gap?: number }) {
  return (
    <col w="full" pad={p.pad ?? 14} gap={p.gap ?? 6} radius={10} fill="surface" border={p.hot === true ? "accent" : "border"} borderWidth={1}>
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

function Banner({ n }: { n: Need }) {
  return (
    <Card hot>
      <row gap={10} align="center">
        <Dot color="accent" />
        <text size={13} weight={600} color="text" grow={1} minW={0} noWrap truncate>{`${n.boxName} is waiting for you`}</text>
        <Button key={`banner-review-${n.id}`} variant="primary" onPress={() => dispatch({ type: "shell", action: { what: "review", host: n.host, kind: n.kind, id: n.id } })}>Review</Button>
      </row>
      <text {...T.caption} wrap>{n.short}</text>
    </Card>
  );
}

function Worker({ w, animate }: { w: WorkerRow; animate: boolean }) {
  const b = w.item;
  const state = boxAttention(b) ? "attention" : b.working ? "working" : boxRunning(b) ? "done" : "idle";
  return (
    <Card>
      <row gap={8} align="center">
        <Light state={state} animate={animate} />
        <text size={13} weight={600} color="text" grow={1} minW={0} noWrap truncate>{b.title}</text>
      </row>
      <text {...T.caption} noWrap truncate>{w.sub}</text>
      <row gap={10} align="center">
        <Link k={`worker-open-${b.key.box}`} onPress={() => dispatch({ type: "openWorker", key: b.key })}>Open box →</Link>
        {w.needs > 0 && (
          <Button key={`worker-review-${b.key.box}`} variant="primary" onPress={() => dispatch({ type: "approvals", action: { op: "reviewBox", host: b.key.host, id: b.key.box } })}>
            {`Review approvals (${w.needs})`}
          </Button>
        )}
      </row>
    </Card>
  );
}

function Empty(p: { title: string; children?: string }) {
  return (
    <Card pad={20}>
      <text size={13} weight={600} color="text">{p.title}</text>
      {p.children !== undefined && <text {...T.caption} wrap>{p.children}</text>}
    </Card>
  );
}

function Overview({ m }: { m: ManagerPageModel }) {
  return (
    <col w="full" gap={18}>
      <text {...T.caption} wrap>{m.subtitle}</text>
      {m.needs.map((n) => <Banner n={n} />)}
      <col w="full" gap={8}>
        <text size={13} weight={600} color="text">{m.workers.length > 0 ? `Workers · ${m.workers.length}` : "Workers"}</text>
        {m.workers.length === 0 && <text {...T.caption}>Workers the manager starts show up here.</text>}
        {m.workers.map((w) => <Worker w={w} animate={m.animate} />)}
      </col>
      <JobList m={m} />
      {m.filesError === undefined && <col w="full" gap={8}>
        <row w="full" gap={8} align="center">
          <text size={13} weight={600} color="text" grow={1}>Latest report</text>
          {m.latest !== undefined && <Link k="all-reports" onPress={() => dispatch({ type: "shell", action: { what: "managerTab", tab: "reports" } })}>Open report</Link>}
        </row>
        {m.latest === undefined
          ? <Empty title="No reports yet" />
          : (
            <Card pad={14} gap={6}>
              <row w="full" gap={8} align="center">
                <text size={13} weight={600} color="text" grow={1} minW={0} noWrap truncate>{m.latest.title}</text>
                <text {...T.caption} noWrap>{m.latest.finished}</text>
              </row>
              {m.latest.summary !== "" && <text size={12} color="text-secondary" wrap>{m.latest.summary}</text>}
              <text size={11} mono color="text-secondary" noWrap truncate>{m.latest.path}</text>
            </Card>
          )}
      </col>}
    </col>
  );
}

/** Why the folders couldn't be read, or that they haven't been yet. */
function Reading({ m }: { m: ManagerPageModel }) {
  if (m.filesError !== undefined) {
    return (
      <Card pad={16} gap={4}>
        <text size={13} weight={600} color="text">Can’t read its reports and jobs</text>
        <text {...T.caption} wrap>{m.filesError}</text>
      </Card>
    );
  }
  if (!m.filesLoaded && !m.stopped) return <text {...T.caption}>Reading its box…</text>;
  return <box />;
}

function ReportItem({ r }: { r: ReportRow }) {
  return (
    <col key={`report-${r.path}`} w="full" px={10} py={8} gap={2} radius={8} fill={r.selected ? "selection" : "canvas"}
      border={r.selected ? "accent" : "canvas"} borderWidth={1} role="button" label={r.name} cursor="pointer" focusable
      hover={r.selected ? "selection" : "hover"} onPress={() => dispatch({ type: "managerReport", path: r.path })}>
      <text size={12} weight={r.selected ? 600 : 400} color="text" noWrap truncate>{r.name}</text>
      {r.finished !== "" && <text {...T.caption} noWrap>{r.finished}</text>}
    </col>
  );
}

function Reports({ m }: { m: ManagerPageModel }) {
  if (m.reports.length === 0) {
    return (
      <col w="full" gap={8}>
        <Reading m={m} />
        {m.filesLoaded && m.filesError === undefined && <Empty title="No reports yet">The first assessment is still running.</Empty>}
      </col>
    );
  }
  return (
    <col w="full" gap={10}>
      <Reading m={m} />
      <row w="full" gap={16} align="start">
        <col w={230} gap={4}>
          <text size={13} weight={600} color="text">{`Reports · ${m.reports.length}`}</text>
          {m.reports.map((r) => <ReportItem r={r} />)}
        </col>
        <col grow={1} minW={0} gap={10}>
          {m.report !== undefined && (
            <row w="full" gap={8} align="center">
              <text size={13} weight={600} color="text" grow={1} minW={0} noWrap truncate>{m.report.name}</text>
              {m.report.finished !== "" && <text {...T.caption} noWrap>{m.report.finished}</text>}
              <Link k="report-files" onPress={() => dispatch({ type: "managerReportInFiles" })}>Open in Files</Link>
            </row>
          )}
          {m.report === undefined && <text {...T.caption}>Reading the report…</text>}
          {m.report?.error !== undefined && <text {...T.caption} color="accent" wrap>{m.report.error}</text>}
          {m.report !== undefined && m.report.error === undefined && (
            <col w="full" radius={10} fill="surface" border="border" borderWidth={1}><slot name="manager-report" /></col>
          )}
        </col>
      </row>
    </col>
  );
}

function JobItem({ j, first }: { j: JobRow; first: boolean }) {
  return (
    <col key={`job-${j.path}`} w="full">
      {!first && <Hairline />}
      <row w="full" px={14} py={11} gap={12} align="center">
        <col grow={1} minW={0} gap={2}>
          <text size={13} weight={600} color="text" noWrap truncate>{j.title}</text>
          <text size={11} mono color="text-secondary" noWrap truncate>{j.path}</text>
        </col>
        {j.when !== "" && <Pill hot={j.due}>{j.when}</Pill>}
      </row>
    </col>
  );
}

function JobList({ m }: { m: ManagerPageModel }) {
  return (
    <col w="full" gap={8}>
      <text size={13} weight={600} color="text">Jobs</text>
      <text {...T.caption} wrap>{JOBS_HELP}</text>
      <Reading m={m} />
      {m.jobs.length === 0 && m.filesLoaded && m.filesError === undefined && <Empty title="No jobs yet." />}
      {m.jobs.length > 0 && (
        <col w="full" radius={10} fill="surface" border="border" borderWidth={1}>
          {m.jobs.map((j, i) => <JobItem j={j} first={i === 0} />)}
        </col>
      )}
    </col>
  );
}

export function managerPage(_view: unknown, m: ManagerPageModel) {
  return (
    <col key="manager-page" w="full" grow={1} minH={0} px={24} py={18} gap={14} scrollY fill="canvas">
      {m.stopped && <text {...T.caption} wrap>{`${m.name} is stopped. Start it to wake its jobs.`}</text>}
      {m.tab === "overview" && <Overview m={m} />}
      {m.tab === "reports" && <Reports m={m} />}
      {m.tab === "jobs" && <JobList m={m} />}
    </col>
  );
}
