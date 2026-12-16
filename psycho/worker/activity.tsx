// A worker's Activity tab (Act 4, board 11), from src/ui/psycho/activity.rs: what it did, newest
// first, with a rail of who asked and the box's facts.
import { dispatch } from "@app";
import type { ActivityModel, Asked, Step } from "../model";
import { Label, T } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { Card } from "../kit/cards";
import { ActivityMarker, Pill } from "../kit/indicators";
import { Avatar } from "../kit/avatar";

function TimelineEntry({ st, last, animate }: { st: Step; last: boolean; animate: boolean }) {
  const r = st.request;
  const answer = (deny: boolean) => () =>
    r !== undefined && dispatch({ type: "approvals", action: { op: "answerInline", host: r.host, kind: r.kind, id: r.id, deny, shown: r.shown } });
  const busy = r?.busy !== undefined;
  // Everything that answers is keyed by the request it was drawn for, as Home's card is, so a
  // press begun on one request's controls can never land on the next one that takes their place.
  const rid = r !== undefined ? `${r.host}-${r.kind}-${r.id}` : "none";
  return (
    <row key={r !== undefined ? `step-request-${rid}` : `step-${st.title}-${st.when}`} w="full" gap={14} align="stretch">
      <col w={22} align="center" gap={4}>
        <ActivityMarker state={st.state} animate={animate} />
        {!last && <box w={1} grow={1} minH={14} fill="border" />}
      </col>
      <col grow={1} minW={0} gap={6} pb={last ? 0 : 18}>
        <row w="full" gap={10} align="center">
          <text size={13.5} weight={500} color="text" grow={1} minW={0} wrap>{st.title}</text>
          {st.when !== "" && <text {...T.caption} noWrap>{st.when}</text>}
        </row>
        {st.detail !== undefined && <text {...T.caption} wrap>{st.detail}</text>}
        {st.chips.length > 0 && (
          <row gap={6} wrap>
            {st.chips.map((c) => <Pill variant="subtle" text={c} />)}
          </row>
        )}
        {r !== undefined && (
          <col w="full" pad={12} gap={10} radius={10} fill="selection" role="group" label={st.title}>
            {r.text !== "" && <text size={13} color="text-secondary" wrap>{r.text}</text>}
            <row gap={8} align="center">
              {r.inline && <Button key={`step-allow-${rid}${r.bind}`} variant="primary" disabled={busy} label={`Allow once: ${st.title}`} onPress={answer(false)} title="Allow once" />}
              {r.inline && <Button key={`step-deny-${rid}${r.bind}`} variant="ghost" disabled={busy} label={`Deny: ${st.title}`} onPress={answer(true)} title="Deny" />}
              <Button key={`step-review-${rid}${r.bind}`} variant={r.inline ? "secondary" : "primary"} disabled={busy}
                onPress={() => dispatch({ type: "shell", action: { what: "review", host: r.host, kind: r.kind, id: r.id } })} title="Review" />
              {busy && <text {...T.caption}>{r.busy === "deny" ? "Denying…" : "Allowing…"}</text>}
            </row>
            {r.error !== undefined && <text size={12} color="warning" wrap>{r.error}</text>}
          </col>
        )}
      </col>
    </row>
  );
}

function AskedCard({ a }: { a: Asked }) {
  return (
    <Card variant="raised" gap={10}>
      <Label>Asked to</Label>
      <row w="full" gap={10} align="center">
        <Avatar avatar={a.avatar} size={28} />
        <col grow={1} minW={0} gap={1}>
          <text size={13} weight={600} color="text" noWrap truncate>{a.name}</text>
          {a.when !== "" && <text {...T.caption} noWrap>{a.when}</text>}
        </col>
      </row>
      {a.quote !== "" && <text size={13} color="text-secondary" wrap>{`“${a.quote}”`}</text>}
    </Card>
  );
}

export function workerActivity(_view: unknown, m: ActivityModel) {
  return (
    <row key="worker-activity" w="full" grow={1} minH={0} gap={28} px={36} pt={26} pb={26} fill="canvas" scrollY align="start">
      <col grow={1} minW={0} gap={14}>
        <Label>What it did</Label>
        {m.steps.length === 0 && <text size={13} color="text-secondary">Nothing yet. Steps show here as it works.</text>}
        <col w="full" gap={0}>
          {m.steps.map((st, i) => <TimelineEntry st={st} last={i === m.steps.length - 1 && m.earlier === 0} animate={m.animate} />)}
        </col>
        {m.earlier > 0 && (
          <row><Link k="steps-earlier" onPress={() => dispatch({ type: "showEarlierSteps" })}>{`Show ${m.earlier} earlier ${m.earlier === 1 ? "step" : "steps"}`}</Link></row>
        )}
      </col>
      <col w={280} gap={14}>
        {m.asked !== undefined && <AskedCard a={m.asked} />}
        <Card variant="raised" gap={10}>
          <Label>This task</Label>
          {m.facts.map((f) => (
            <row key={`fact-${f.key}`} w="full" gap={10} align="start">
              <text size={12.5} color="text-secondary" w={80} noWrap>{f.key}</text>
              <text size={12.5} color="text" grow={1} minW={0} wrap>{f.value}</text>
            </row>
          ))}
        </Card>
        <Button key="open-terminal" variant="secondary" onPress={() => dispatch({ type: "shell", action: { what: "workerTab", tab: "terminal" } })} title="Open the terminal" />
      </col>
    </row>
  );
}
