// A worker's Activity tab (Act 4, board 11), from src/ui/psycho/activity.rs: what it did, newest
// first, with a rail of who asked and the box's facts.
import { dispatch } from "@app";
import type { ActivityModel, Asked, Step } from "../model";
import { Avatar } from "../shell/kit";
import { Label, T } from "../kit/text";
import { Button, Link } from "../kit/buttons";

function Marker({ state, animate }: { state: string; animate: boolean }) {
  if (state === "waiting") return <row w={22} h={22} center><statusLight light="attention" /></row>;
  if (state === "working") return <row w={22} h={22} center><statusLight light="on" working animate={animate} /></row>;
  return (
    <row w={22} h={22} radius={11} center fill="selection">
      <text size={12} weight={700} color="success">✓</text>
    </row>
  );
}

function StepRow({ st, last, animate }: { st: Step; last: boolean; animate: boolean }) {
  const r = st.request;
  const answer = (deny: boolean) => () =>
    r !== undefined && dispatch({ type: "approvals", action: { op: "answerInline", host: r.host, kind: r.kind, id: r.id, deny } });
  const busy = r?.busy !== undefined;
  return (
    <row key={`step-${st.title}-${st.when}`} w="full" gap={14} align="stretch">
      <col w={22} align="center" gap={4}>
        <Marker state={st.state} animate={animate} />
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
            {st.chips.map((c) => <row h={22} px={8} center radius={7} fill="selection"><text size={12} weight={500} color="text-secondary" noWrap>{c}</text></row>)}
          </row>
        )}
        {r !== undefined && (
          <col w="full" pad={12} gap={10} radius={10} fill="selection" role="group" label={st.title}>
            {r.text !== "" && <text size={13} color="text-secondary" wrap>{r.text}</text>}
            <row gap={8} align="center">
              {r.inline && <Button key="step-allow" variant="primary" disabled={busy} label={`Allow once: ${st.title}`} onPress={answer(false)}>Allow once</Button>}
              {r.inline && <Button key="step-deny" variant="ghost" disabled={busy} label={`Deny: ${st.title}`} onPress={answer(true)}>Deny</Button>}
              <Button key="step-review" variant={r.inline ? "secondary" : "primary"} disabled={busy}
                onPress={() => dispatch({ type: "shell", action: { what: "review", host: r.host, kind: r.kind, id: r.id } })}>Review</Button>
              {busy && <text {...T.caption}>{r.busy === "deny" ? "Denying…" : "Allowing…"}</text>}
            </row>
            {r.error !== undefined && <text size={12} color="warning" wrap>{r.error}</text>}
          </col>
        )}
      </col>
    </row>
  );
}

function Card(p: { children?: import("@rune/ui").Child }) {
  return <col w="full" pad={16} gap={10} radius={14} fill="surface" shadow="card">{p.children}</col>;
}

function AskedCard({ a }: { a: Asked }) {
  return (
    <Card>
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
          {m.steps.map((st, i) => <StepRow st={st} last={i === m.steps.length - 1 && m.earlier === 0} animate={m.animate} />)}
        </col>
        {m.earlier > 0 && (
          <row><Link k="steps-earlier" onPress={() => dispatch({ type: "showEarlierSteps" })}>{`Show ${m.earlier} earlier ${m.earlier === 1 ? "step" : "steps"}`}</Link></row>
        )}
      </col>
      <col w={280} gap={14}>
        {m.asked !== undefined && <AskedCard a={m.asked} />}
        <Card>
          <Label>This box</Label>
          {m.facts.map((f) => (
            <row key={`fact-${f.key}`} w="full" gap={10} align="start">
              <text size={12.5} color="text-secondary" w={80} noWrap>{f.key}</text>
              <text size={12.5} color="text" grow={1} minW={0} wrap>{f.value}</text>
            </row>
          ))}
        </Card>
        <Button key="open-terminal" variant="secondary" onPress={() => dispatch({ type: "shell", action: { what: "workerTab", tab: "terminal" } })}>Open the terminal</Button>
      </col>
    </row>
  );
}
