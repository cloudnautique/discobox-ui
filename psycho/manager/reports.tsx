// A manager's Reports (Act 6, §2; docs/design/new-shell/SPEC.md §4), drawn from
// src/ui/psycho/managers.rs: the reports it wrote in its box, newest first, and the one open. Its
// schedule, tasks and latest report are in the pane beside its chat (psycho/manager/pane.tsx).
import { send } from "../send";
import type { ManagerPageModel, ReportRow } from "../model";
import { T } from "../kit/text";
import { Link } from "../kit/buttons";
import { Card } from "../kit/cards";
import { Empty } from "../kit/empty";

/** Why the folders couldn't be read, or that they haven't been yet. */
function Reading({ m }: { m: ManagerPageModel }) {
  if (m.filesError !== undefined) {
    return (
      <Card variant="outlined" pad={16} gap={4}>
        <text size={13} weight={600} color="text">Can’t read its reports and what it has scheduled</text>
        <text {...T.caption} wrap>{m.filesError}</text>
      </Card>
    );
  }
  if (!m.filesLoaded && !m.stopped) return <text {...T.caption}>Reading its files…</text>;
  return <box />;
}

function ReportItem({ r }: { r: ReportRow }) {
  return (
    <col key={`report-${r.path}`} w="full" px={10} py={8} gap={2} radius={8} fill={r.selected ? "selection" : "canvas"}
      border={r.selected ? "accent" : "canvas"} borderWidth={1} role="button" label={r.name} cursor="pointer" focusable
      hover={r.selected ? "selection" : "hover"} onPress={() => send.managers({ op: "report", path: r.path })}>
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
        {m.filesLoaded && m.filesError === undefined && <Empty variant="card" title="No reports yet">The first assessment is still running.</Empty>}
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
              <Link k="report-files" onPress={() => send.managers({ op: "reportInFiles" })}>Open in Files</Link>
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

export function managerPage(_view: unknown, m: ManagerPageModel) {
  return (
    <col key="manager-page" w="full" grow={1} minH={0} px={24} py={18} gap={14} scrollY fill="canvas">
      {m.stopped && <text {...T.caption} wrap>{`${m.name} is stopped. Start it to run what it has scheduled.`}</text>}
      <Reports m={m} />
    </col>
  );
}
