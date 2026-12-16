// The Work page (docs/design/new-shell/SPEC.md §5a): leads grouped into state sections, from
// src/ui/psycho/work.rs. Opening a lead and the box menu go through Rust.
import { dispatch } from "@app";
import type { IconName } from "@rune/ui";
import type { InboxFilter, InboxModel, Lead, WorkSection } from "../model";
import { Label, T } from "../kit/text";
import { Button } from "../kit/buttons";
import { Empty } from "../kit/empty";
import { SelectableRow } from "../kit/rows";

const INTRO = "Every manager and task that leads work, by what its work needs. Open one to see its agent with its tasks beside it.";

const FILTERS: [InboxFilter, string][] = [
  ["all", "All"], ["needsYou", "Needs you"], ["working", "Working"], ["running", "Running"], ["stopped", "Stopped"],
];

function SectionHeader({ section }: { section: WorkSection }) {
  const chevron: IconName = section.collapsed ? "chevron-right" : "chevron-down";
  const count = section.leads.length;
  const title = <Label>{`${section.title} · ${count}`}</Label>;
  if (!section.foldable) {
    return (
      <row key={`work-section-${section.state}`} w="full" pt={14} pb={4} px={8} align="center" role="heading"
        label={`${section.title}, ${count}`}>{title}</row>
    );
  }
  return (
    <semantics expanded={!section.collapsed}>
      <row key={`work-section-${section.state}`} w="full" pt={14} pb={4} px={8} gap={6} align="center"
        cursor="pointer" focusable role="button" label={`${section.title}, ${count}`}
        onPress={() => dispatch({ type: "work", action: { op: "toggleSection", state: section.state } })}>
        <icon size={10} color="text-tertiary">{chevron}</icon>
        {title}
      </row>
    </semantics>
  );
}

function LeadRow(p: { lead: Lead; needsYou: boolean; showComputer: boolean; animate: boolean }) {
  const { lead } = p;
  const status = [lead.status];
  if (lead.source !== undefined) status.push(lead.source);
  else if (p.showComputer) status.push(lead.computer);
  return (
    <contextMenu menu="lead" host={lead.key.host} box={lead.key.box}>
      <SelectableRow variant="page" key={`lead-${lead.key.host}-${lead.key.box}`} reachable={lead.reachable}
        label={`${lead.title}, ${lead.status}`} onPress={() => dispatch({ type: "work", action: { op: "openLead", key: lead.key } })}>
        <statusLight light={lead.light} working={lead.working} animate={p.animate} />
        <col grow={1} minW={0} gap={2}>
          <text size={13} weight={500} color="text" noWrap truncate>{lead.title}</text>
          <text {...T.caption} {...(p.needsYou ? { color: "accent" as const } : {})} noWrap truncate>{status.join(" · ")}</text>
          {lead.activity !== undefined && <text {...T.caption} color="text-tertiary" maxLines={2}>{lead.activity}</text>}
        </col>
        {lead.place.length > 0 && <text {...T.caption} color="text-tertiary" noWrap truncate maxW={320}>{lead.place.join(" · ")}</text>}
        <row w={34} gap={4} align="center" {...(lead.tasks > 0 ? { label: `${lead.tasks} tasks` } : {})}>
          {lead.tasks > 0 && <icon size={12} color="text-tertiary">{"branch" as const}</icon>}
          {lead.tasks > 0 && <text {...T.caption}>{lead.tasks}</text>}
        </row>
      </SelectableRow>
    </contextMenu>
  );
}

function InboxEmpty({ m }: { m: InboxModel }) {
  const message = !m.loaded
    ? "Loading work…"
    : m.filter === "all"
      ? "No work yet"
      : "No matching work";
  return (
    <Empty variant="centered" title={message}>
      {m.loaded && m.filter !== "all" && (
        <Button key="clear-inbox-filter" title="Show all work"
          onPress={() => dispatch({ type: "work", action: { op: "filter", filter: "all" } })} />
      )}
    </Empty>
  );
}

type Row = { section: WorkSection } | { lead: Lead; needsYou: boolean };

function rows(m: InboxModel): Row[] {
  const out: Row[] = [];
  for (const section of m.sections) {
    out.push({ section });
    if (!section.collapsed) {
      for (const lead of section.leads) out.push({ lead, needsYou: section.state === "needsYou" });
    }
  }
  return out;
}

// The app renders this view only when its model changed, so each render's rows are new.
let renders = 0;

export function workInbox(_view: unknown, m: InboxModel) {
  const list = rows(m);
  renders += 1;
  const render = (row: Row) =>
    "section" in row ? (
      <SectionHeader section={row.section} />
    ) : (
      <LeadRow lead={row.lead} needsYou={row.needsYou} showComputer={m.showComputer} animate={m.animateLights} />
    );
  const key = (row: Row) =>
    "section" in row ? `work-section-${row.section.state}` : `lead-${row.lead.key.host}-${row.lead.key.box}`;
  return (
    <col key="work-page" w="full" grow={1} minH={0} px={40} pt={28} gap={14} fill="canvas" align="center">
      <col w="full" maxW={1500} grow={1} minH={0} gap={14}>
        <col w="full" gap={6}>
          <text size={22} weight={600} color="text" role="heading" label="Work">Work</text>
          <text size={13} color="text-secondary" wrap>{INTRO}</text>
        </col>
        <row w="full">
          <segmented name="work-filter" options={FILTERS.map(([, title]) => title)} selected={FILTERS.findIndex(([f]) => f === m.filter)} w={460}
            onPick={(e) => dispatch({ type: "work", action: { op: "filter", filter: FILTERS[e.index]![0] } })} />
        </row>
        {(!m.loaded || m.sections.length === 0) && <InboxEmpty m={m} />}
        <virtualList key="work-list" pb={20} gap={2} role="list" label="Work inbox" w="full" grow={1} minH={0}
          count={list.length} estimatedRowHeight={52} version={renders}
          rowKey={(i) => key(list[i]!)} renderRow={(i) => render(list[i]!)} />
      </col>
    </col>
  );
}
