// The panel (docs/design/new-shell/SPEC.md §3), over or beside a workspace's terminal. Tucked it is
// only the pill bar in the header (psycho/workspace/header.tsx); `src/ui/workspace.rs` places it.
// Copy is verbatim from the prototype's panel.tsx.
import { dispatch } from "@app";
import type { Child } from "@rune/ui";
import type { PanelForward, PanelModel, PanelService, PanelTab, UsageLine, WorkerRow } from "../model";
import { Btn, Dot, Hairline, Label, Light, Link, T, boxAttention, boxRunning } from "../shell/kit";

const TABS: [string, PanelTab][] = [["Overview", "overview"], ["Services", "services"], ["Workers", "workers"], ["Activity", "activity"]];
const CORNERS = ["Top left", "Top right", "Bottom left", "Bottom right"];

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
            <Btn k={`panel-review-${n.id}`} kind="primary" onPress={() => dispatch({ type: "shellReview", host: n.host, kind: n.kind, id: n.id })}>Review</Btn>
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

function Services({ services, forwards, error, full }: { services: PanelService[]; forwards: PanelForward[]; error?: string; full?: boolean }) {
  if (services.length === 0 && forwards.length === 0 && error !== undefined) return <Muted>{`Couldn’t read its services. ${error}`}</Muted>;
  if (services.length === 0 && forwards.length === 0) return <Muted>No services yet. Ones its box declares, or that its agent starts, show here with their ports.</Muted>;
  return (
    <col w="full" gap={7}>
      {services.map((svc, i) => (
        <col key={`panel-svc-${i}`} w="full" gap={3}>
          <row w="full" gap={8} align="center">
            <Dot color={svc.status === "running" ? "success" : "text-tertiary"} ring={svc.status !== "running"} size={7} />
            <text size={12} weight={600} color="text" grow={1} noWrap truncate>{svc.name}</text>
            <text {...T.caption}>{svc.status}</text>
          </row>
          {svc.ports.map((p) => (
            <row key={`panel-port-${i}-${p.port}`} w="full" gap={8} pl={15} align="center">
              <text {...T.caption} color="text-secondary" noWrap>{`:${p.port}`}</text>
              <text {...T.caption} color={p.address !== undefined ? "accent" : "text-tertiary"} grow={1} noWrap truncate>
                {p.address !== undefined ? `→ ${p.address}` : "not forwarded yet"}
              </text>
            </row>
          ))}
          {full === true && svc.ports.length > 0 && <text {...T.caption} pl={15}>Forwarded while this window is open.</text>}
        </col>
      ))}
      {forwards.map((f, i) => (
        <col key={`panel-forward-${i}`} w="full" gap={3}>
          <row w="full" gap={8} align="center">
            <Dot color="success" size={7} />
            <text size={12} weight={600} color="text" grow={1} noWrap truncate>{f.title}</text>
            {f.desktop && <Btn k="panel-open-desktop" disabled={f.opening} onPress={() => dispatch({ type: "openDesktop" })}>Open Desktop</Btn>}
          </row>
          <text {...T.caption} color="text-secondary" pl={15} noWrap truncate>{`→ ${f.address}`}</text>
        </col>
      ))}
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
  if (m.tab === "services") return <Section t="Services and ports"><Services services={m.services} forwards={m.forwards} error={m.servicesError} full /></Section>;
  if (m.manager && m.tab === "workers") {
    return <Section t="Workers" n={String(m.workers.length)}><Workers m={m} all /></Section>;
  }
  if (m.manager && m.tab === "activity") return <Section t="Activity"><Activity m={m} /></Section>;
  return (
    <col w="full" gap={13}>
      <Section t="Needs you"><Needs m={m} /></Section>
      {m.manager && <Section t="Workers" n={String(m.workers.length)}><Workers m={m} /></Section>}
      <Section t="Services and ports"><Services services={m.services} forwards={m.forwards} error={m.servicesError} /></Section>
      {m.manager && <Section t="Jobs" n={m.jobs.length > 0 ? String(m.jobs.length) : undefined}><Jobs m={m} /></Section>}
      <Section t={m.usage.title} action={<Link k="panel-usage" onPress={() => dispatch({ type: "harnessesTab", tab: "usage" })}>Usage</Link>}>
        <Usage u={m.usage} />
      </Section>
      {m.manager && <Section t="Activity"><Activity m={m} /></Section>}
    </col>
  );
}

function Corners({ m }: { m: PanelModel }) {
  const cell = (i: number) => (
    <box key={`panel-corner-${i}`} w={10} h={8} radius={2} fill={i === m.corner ? "accent" : "border"} role="button"
      label={CORNERS[i]!} cursor="pointer" focusable onPress={() => dispatch({ type: "panelCorner", corner: i })} />
  );
  return <col gap={2} pad={3} radius={4} border="border" borderWidth={1}><row gap={2}>{cell(0)}{cell(1)}</row><row gap={2}>{cell(2)}{cell(3)}</row></col>;
}

export function panel(_view: unknown, m: PanelModel) {
  const docked = m.docked;
  const tabs = m.manager ? TABS : TABS.slice(0, 2);
  const foot = docked
    ? "Docked here: the terminal is narrower, and nothing covers it. Float puts it back over the terminal."
    : "Typing in the terminal tucks it back into the pill bar. Pick a corner, or Dock it beside the terminal.";
  return (
    <col key="shell-panel" w="full" {...(docked ? { h: "full" as const, scrollY: true } : { radius: 12, border: "border" as const, borderWidth: 1 })}
      fill="surface" pad={14} gap={12}>
      <row w="full" gap={8} align="center">
        <text size={13} weight={600} color="text" grow={1} noWrap truncate>{m.name}</text>
        {m.link !== undefined && <Link k="panel-link" onPress={() => dispatch({ type: "panelLink" })}>{m.link}</Link>}
        {!docked && <Corners m={m} />}
        <Link k="panel-dock" onPress={() => dispatch({ type: "dockPanel", docked: !docked })}>{docked ? "Float" : "Dock"}</Link>
        <row key="panel-tuck" h={22} px={6} center radius={6} role="button" label="Tuck the panel" cursor="pointer" focusable hover="hover"
          onPress={() => dispatch({ type: "togglePanel" })}>
          <text {...T.caption} color="text-tertiary" noWrap>{m.shortcut}</text>
        </row>
      </row>
      <row w="full" gap={2} pad={2} radius={8} fill="hover" role="tablist" label="Panel">
        {tabs.map(([t, id]) => (
          <row key={`panel-tab-${id}`} grow={1} h={24} center radius={6} fill={id === m.tab ? "surface" : "hover"} border={id === m.tab ? "border" : "hover"}
            borderWidth={1} role="tab" label={t} selected={id === m.tab} cursor="pointer" focusable onPress={() => dispatch({ type: "openPanel", tab: id })}>
            <text {...T.caption} color={id === m.tab ? "text" : "text-secondary"} weight={id === m.tab ? 600 : 400}>{t}</text>
          </row>
        ))}
      </row>
      <Hairline />
      <Body m={m} />
      <Hairline />
      <text {...T.caption} color="text-tertiary" wrap w="full">{foot}</text>
    </col>
  );
}
