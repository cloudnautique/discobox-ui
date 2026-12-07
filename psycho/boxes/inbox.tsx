// The work inbox: leads grouped into state sections, from the `boxes` area's inbox model
// (src/ui/psycho/work.rs). Opening a lead and the box menu go through Rust; copy is verbatim
// from the Rust view this replaced.
import { dispatch } from "@app";
import type { IconName } from "@rune/ui";
import type { InboxModel, Lead, WorkSection } from "../model";
import { Button, CALLOUT, CALLOUT_MEDIUM, CAPTION } from "../widgets";

function SectionHeader({ section }: { section: WorkSection }) {
  const chevron: IconName = section.collapsed ? "chevron-right" : "chevron-down";
  const count = section.leads.length;
  return (
    <semantics expanded={!section.collapsed}>
      <row key={`work-section-${section.state}`} w="full" pt={10} pb={5} px={4} gap={6} align="center"
        cursor="pointer" role="button" label={`${section.title}, ${count}`}
        onPress={() => dispatch({ type: "toggleInboxSection", state: section.state })}>
        <icon size={10} color="text-tertiary">{chevron}</icon>
        <text {...CAPTION} weight="semibold" color={section.state === "needsYou" ? "warning" : "text-secondary"}>
          {section.title}
        </text>
        <text size={10} color="text-tertiary">{count}</text>
      </row>
    </semantics>
  );
}

function LeadRow(p: { lead: Lead; needsYou: boolean; showComputer: boolean; animate: boolean }) {
  const { lead } = p;
  const status = [lead.status];
  if (lead.source !== undefined) {
    status.push(lead.source);
  } else if (p.showComputer) {
    status.push(lead.computer);
  }
  return (
    <contextMenu menu="lead" host={lead.key.host} box={lead.key.box}>
      <semantics role="option" checked={lead.selected}>
        <row key={`lead-${lead.key.host}-${lead.key.box}`} w="full" pl={4} pr={6} py={5} gap={3} radius={6}
          opacity={lead.reachable ? 1 : 0.6} fill={lead.selected ? "selection" : undefined}
          hover={lead.selected ? "selection" : "hover"} cursor="pointer" label={`${lead.title}, ${lead.status}`}
          onPress={() => dispatch({ type: "openLead", key: lead.key })}>
          <statusLight light={lead.light} working={lead.working} animate={p.animate} />
          <col grow={1} minW={0} gap={2}>
            <text {...CALLOUT_MEDIUM} maxLines={2}>{lead.title}</text>
            <text {...CAPTION} color={p.needsYou ? "warning" : "text-secondary"} truncate>{status.join(" · ")}</text>
            {lead.place.length > 0 && <text size={10} color="text-tertiary" truncate>{lead.place.join(" · ")}</text>}
            {lead.activity !== undefined && <text size={10} color="text-tertiary" maxLines={2}>{lead.activity}</text>}
          </col>
          {lead.tasks > 0 && (
            <row gap={3} align="center" label={`${lead.tasks} tasks`}>
              <icon size={11} color="text-tertiary">{"branch" as const}</icon>
              <text {...CAPTION} color="text-tertiary">{lead.tasks}</text>
            </row>
          )}
        </row>
      </semantics>
    </contextMenu>
  );
}

function Empty({ m }: { m: InboxModel }) {
  const message = !m.loaded
    ? "Loading work…"
    : m.filter === "all" && m.search === ""
      ? "No work yet"
      : "No matching work";
  return (
    <col w="full" pad={16} gap={8} center>
      <text {...CALLOUT} color="text-secondary" maxLines={4}>{message}</text>
      {m.loaded && m.filter !== "all" && (
        <Button key="clear-inbox-filter" title="Show all work"
          onPress={() => dispatch({ type: "setInboxFilter", filter: "all" })} />
      )}
    </col>
  );
}

export function inbox(_view: unknown, m: InboxModel) {
  return (
    <col w="full" grow={1} minH={0}>
      <col key="work-list" w="full" px={7} pb={8} gap={1} role="list" label="Work inbox" scrollY grow={1} minH={0}>
        {(!m.loaded || m.sections.length === 0) && <Empty m={m} />}
        {m.sections.map((section) => [
          <SectionHeader section={section} />,
          section.collapsed
            ? null
            : section.leads.map((lead) => (
                <LeadRow lead={lead} needsYou={section.state === "needsYou"} showComputer={m.showComputer}
                  animate={m.animateLights} />
              )),
        ])}
      </col>
    </col>
  );
}
