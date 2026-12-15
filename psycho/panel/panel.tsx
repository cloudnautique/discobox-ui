// The panel (docs/design/new-shell/SPEC.md §3), over or beside a workspace's terminal. Tucked it is
// only the pill bar in the header (psycho/workspace/header.tsx); `src/ui/workspace.rs` places it.
// Copy is verbatim from the prototype's panel.tsx.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { PanelModel, PanelTab, UsageLine, WorkerRow } from "../model";
import { BoxFacts, Tags } from "../inspector/facts";
import { Services } from "../inspector/services";
import { Btn, Dot, Hairline, Label, Light, Link, T, boxAttention, boxRunning } from "../shell/kit";

const TABS: [string, PanelTab][] = [["Overview", "overview"], ["Details", "details"], ["Services", "services"], ["Workers", "workers"], ["Activity", "activity"]];

function Section(p: { t: string; n?: string; action?: Child; children?: Child }) {
  return (
    <col w="full" gap={6}>
      <row w="full" gap={6} align="center">
        <Label>{p.t}</Label>
        {p.n !== undefined && <text {...T.caption}>{p.n}</text>}
        <box grow={1} />
        {p.action}
      </row>
      {p.children}
    </col>
  );
}

function Muted(p: { children: string }) {
  return <text {...T.caption} color="text-tertiary" wrap w="full">{p.children}</text>;
}

function Needs({ m }: { m: PanelModel }) {
  if (m.needs.length === 0) return <Muted>{m.needsUnreadable ? "Couldn’t read requests." : m.needsUnread ? "Checking for requests…" : "Nothing needs you."}</Muted>;
  return (
    <col w="full" gap={6}>
      {m.needs.map((n) => (
        <col key={`panel-need-${n.id}`} w="full" pad={10} gap={6} radius={8} fill="selection" border="accent" borderWidth={1}>
          <text size={13} weight={600} color="text" wrap>{`${n.short} · ${n.boxName}`}</text>
          <row gap={6}>
            <Btn k={`panel-review-${n.id}`} kind="primary" onPress={() => dispatch({ type: "shell", action: { what: "review", host: n.host, kind: n.kind, id: n.id } })}>Review</Btn>
          </row>
        </col>
      ))}
    </col>
  );
}

function Workers({ m, all }: { m: PanelModel; all?: boolean }) {
  if (m.workers.length === 0) return <Muted>Workers it starts show up here.</Muted>;
  const rows: WorkerRow[] = all === true ? m.workers : m.workers.slice(0, 3);
  return (
    <col w="full" gap={5}>
      {rows.map((w) => {
        const b = w.item;
        const state = boxAttention(b) ? "attention" : b.working ? "working" : boxRunning(b) ? "done" : "idle";
        return (
          <row key={`panel-worker-${b.key.box}`} w="full" gap={8} align="center">
            <Light state={state} animate={m.animate} />
            <col grow={1} minW={0} gap={0}>
              <text size={12} color="text" noWrap truncate>{b.title}</text>
              {all === true && <text {...T.caption} noWrap truncate>{w.sub}</text>}
            </col>
            {all !== true && <text {...T.caption} noWrap>{w.needs > 0 ? "needs you" : b.lifecycleTitle}</text>}
            <Link k={`panel-open-${b.key.box}`} onPress={() => dispatch({ type: "openWorker", key: b.key })}>Open</Link>
          </row>
        );
      })}
    </col>
  );
}

function Jobs({ m }: { m: PanelModel }) {
  if (m.jobsError !== undefined) return <Muted>{`Can’t read its jobs: ${m.jobsError}`}</Muted>;
  if (m.jobs.length === 0) return <Muted>No jobs yet.</Muted>;
  return (
    <col w="full" gap={5}>
      {m.jobs.map((j) => (
        <row key={`panel-job-${j.path}`} w="full" gap={8} align="center">
          <text size={12} color="text" grow={1} minW={0} noWrap truncate>{j.title}</text>
          <text {...T.caption} color={j.due ? "accent" : "text-secondary"} noWrap>{j.when}</text>
        </row>
      ))}
    </col>
  );
}

function Activity({ m }: { m: PanelModel }) {
  if (m.activity.length === 0) return <Muted>No activity yet.</Muted>;
  return (
    <col w="full" gap={5}>
      {m.activity.map((a, i) => (
        <row key={`panel-activity-${i}`} w="full" gap={8} align="center">
          <text {...T.caption} w={64} noWrap>{a.when}</text>
          <text size={12} color="text" grow={1} minW={0} noWrap truncate>{a.text}</text>
        </row>
      ))}
    </col>
  );
}

/** The Overview's short view of the same ServicesModel the Services section draws in full. */
function ServicesSummary({ m }: { m: PanelModel }) {
  const sv = m.services;
  if (!sv.running) return <Muted>Start this box to open its services and ports.</Muted>;
  if (!sv.current || sv.loading) return <Muted>Finding ports…</Muted>;
  const none = sv.desktop.length === 0 && sv.rows.length === 0 && sv.other.length === 0;
  return (
    <col w="full" gap={7}>
      {sv.errors.map((e, i) => <Muted key={`panel-svc-error-${i}`}>{e}</Muted>)}
      {none && sv.errors.length === 0 && <Muted>No services or ports reported.</Muted>}
      {sv.desktop.map((d) => (
        <row key={`panel-desktop-${d.port}`} w="full" gap={8} align="center">
          <Dot color="success" size={7} />
          <text size={12} weight={600} color="text" grow={1} noWrap truncate>{`Desktop · Box ${d.port} · ${d.proto.toUpperCase()}`}</text>
          <Btn k="panel-open-desktop" disabled={sv.desktopOpening} onPress={() => dispatch({ type: "openDesktop" })}>Open Desktop</Btn>
        </row>
      ))}
      {sv.rows.map((r) => (
        <row key={`panel-svc-${r.id}`} w="full" gap={8} align="center">
          <Dot color={r.status === "running" ? "success" : "text-tertiary"} ring={r.status !== "running"} size={7} />
          <text size={12} weight={600} color="text" grow={1} noWrap truncate>{r.name}</text>
          <text {...T.caption}>{r.status}</text>
        </row>
      ))}
      {sv.other.length > 0 && <text {...T.caption}>{`${sv.other.length} other ${sv.other.length === 1 ? "port" : "ports"}`}</text>}
      <Link k="panel-all-services" onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: "services" } })}>All services and ports</Link>
    </col>
  );
}

function Usage({ u }: { u: UsageLine }) {
  if (u.empty !== undefined) return <Muted>{u.empty}</Muted>;
  return (
    <col w="full" gap={5}>
      {u.rows.map((r) => (
        <row key={`panel-usage-${r.title}`} w="full" gap={8} align="center">
          <text {...T.caption} w={36}>{r.title}</text>
          <row w={130} h={6} radius={3} fill="border"><box w={130 * r.used} h={6} radius={3} fill={r.hot ? "accent" : "text"} /></row>
          <text {...T.caption} color={r.hot ? "accent" : "text"} noWrap>{r.text}</text>
        </row>
      ))}
    </col>
  );
}

function Body({ m }: { m: PanelModel }) {
  if (m.tab === "details") {
    return (
      <col w="full" gap={13}>
        <Section t="Details"><BoxFacts facts={m.facts} description={m.description} heading={false} /></Section>
        <Section t="Tags"><Tags tags={m.tags} /></Section>
      </col>
    );
  }
  if (m.tab === "services") return <Section t="Services and ports"><Services m={m.services} /></Section>;
  if (m.manager && m.tab === "workers") {
    return <Section t="Workers" n={String(m.workers.length)}><Workers m={m} all /></Section>;
  }
  if (m.manager && m.tab === "activity") return <Section t="Activity"><Activity m={m} /></Section>;
  return (
    <col w="full" gap={13}>
      <Section t="Needs you"><Needs m={m} /></Section>
      {m.manager && <Section t="Workers" n={String(m.workers.length)}><Workers m={m} /></Section>}
      <Section t="Services and ports"><ServicesSummary m={m} /></Section>
      {m.manager && <Section t="Jobs" n={m.jobs.length > 0 ? String(m.jobs.length) : undefined}><Jobs m={m} /></Section>}
      <Section t={m.usage.title} action={<Link k="panel-usage" onPress={() => dispatch({ type: "shell", action: { what: "harnessesTab", tab: "usage" } })}>Usage</Link>}>
        <Usage u={m.usage} />
      </Section>
      {m.manager && <Section t="Activity"><Activity m={m} /></Section>}
    </col>
  );
}

export function panel(_view: unknown, m: PanelModel) {
  const docked = m.docked;
  const tabs = m.manager ? TABS : TABS.slice(0, 3);
  const foot = docked
    ? "Docked beside the terminal."
    : "Typing in the terminal tucks it back into the pill bar.";
  return (
    <col key="shell-panel" w="full" {...(docked ? { h: "full" as const, scrollY: true } : { radius: 12, border: "border" as const, borderWidth: 1 })}
      fill="surface" pad={14} gap={12}>
      {!docked && <panelGrip />}
      <row w="full" gap={8} align="start">
        <text size={13} weight={600} color="text" grow={1} minW={0} wrap maxLines={2} truncate label={m.name} help={m.name}>{m.name}</text>
        <row key="panel-tuck" h={22} px={6} center radius={6} role="button" label={`Tuck the panel (${m.shortcut})`} help={`Tuck the panel (${m.shortcut})`}
          cursor="pointer" focusable hover="hover" onPress={() => dispatch({ type: "shell", action: { what: "togglePanel" } })}>
          <text {...T.caption} color="text-tertiary" noWrap>{m.shortcut}</text>
        </row>
      </row>
      {m.switch !== undefined && (
        <row w="full" gap={6} align="center">
          <text {...T.caption} noWrap>Showing</text>
          <row key="panel-box-menu" h={24} pl={9} pr={6} gap={6} align="center" radius={6} fill="surface" border="border" borderWidth={1}
            hover="hover" cursor="pointer" focusable role="button" label={`${m.switch}: ${m.name}. Switch the panel to another box`}
            help={`Switch the panel to this box’s manager or workers · ${m.shortcut} tucks it`} onPress={() => dispatch({ type: "shell", action: { what: "panelBoxMenu" } })}>
            <text {...T.caption} color="text" noWrap>{m.switch}</text>
            <icon size={11} color="text-secondary">{"chevron-down" as const}</icon>
          </row>
        </row>
      )}
      <row w="full" gap={2} pad={2} radius={8} fill="hover" role="tablist" label="Panel">
        {tabs.map(([t, id]) => (
          <row key={`panel-tab-${id}`} grow={1} h={24} center radius={6} fill={id === m.tab ? "surface" : "hover"} border={id === m.tab ? "border" : "hover"}
            borderWidth={1} role="tab" label={t} selected={id === m.tab} cursor="pointer" focusable onPress={() => dispatch({ type: "shell", action: { what: "openPanel", tab: id } })}>
            <text {...T.caption} color={id === m.tab ? "text" : "text-secondary"} weight={id === m.tab ? 600 : 400}>{t}</text>
          </row>
        ))}
      </row>
      <Hairline />
      {docked ? <Body m={m} /> : <col w="full" maxH={520} scrollY><Body m={m} /></col>}
      <Hairline />
      <row w="full" gap={8} align="center">
        <text {...T.caption} color="text-tertiary" wrap grow={1} minW={0}>{foot}</text>
        <Link k="panel-dock" onPress={() => dispatch({ type: "shell", action: { what: "dockPanel", docked: !docked } })}>{docked ? "Undock" : "Dock"}</Link>
      </row>
    </col>
  );
}
