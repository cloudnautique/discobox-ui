// What answers a request, wherever it is drawn (src/ui/psycho/asks.rs): Allow once, Deny and
// Review. A request that isn't a repository-scoped GitHub one has Review only, which reviews it on
// the Needs you page.
import { send } from "../send";
import type { NeedCard, RequestCard } from "../model";
import { T } from "../kit/text";
import { Button } from "../kit/buttons";
import { Avatar } from "../kit/avatar";

/** A request's identity, for the keys of what is drawn for it. */
export const requestId = (r: RequestCard) => `${r.host}-${r.kind}-${r.id}`;

/** *Allowing…* while an answer is on its way. */
export function Answering({ r }: { r: RequestCard }) {
  return <text {...T.caption}>{r.busy === "deny" ? "Denying…" : "Allowing…"}</text>;
}

/** Why the last answer didn't go through. */
export function AnswerError({ why }: { why: string }) {
  return <text size={12} color="warning" wrap>{why}</text>;
}

/** The buttons. `title` is what they answer, for their labels. `layout` is their order: `card` ends
 * with Allow once, at the card's edge; `step` starts with it and says the answer is on its way
 * beside it.
 *
 * Each is keyed by the request and what it was drawn with, so a press begun on one request's
 * controls can never land on the next one that takes their place. */
export function RequestActions({ r, title, layout }: { r: RequestCard; title: string; layout: "card" | "step" }) {
  const busy = r.busy !== undefined;
  const key = (what: string) => `${layout === "card" ? "home-card" : "step"}-${what}-${requestId(r)}${r.bind}`;
  const answer = (deny: boolean) => () =>
    send.approvals({ op: "answerInline", host: r.host, kind: r.kind, id: r.id, deny, shown: r.shown });
  const allow = r.inline && <Button key={key("allow")} variant="primary" disabled={busy} label={`Allow once: ${title}`} onPress={answer(false)} title="Allow once" />;
  const deny = r.inline && <Button key={key("deny")} variant="ghost" disabled={busy} label={`Deny: ${title}`} onPress={answer(true)} title="Deny" />;
  const review = (
    <Button key={key("review")} variant={r.inline ? "secondary" : "primary"} disabled={busy}
      onPress={() => send.shell({ op: "review", host: r.host, kind: r.kind, id: r.id })} title="Review" />
  );
  if (layout === "card") return <row gap={8} align="center">{deny}{review}{allow}</row>;
  return <row gap={8} align="center">{allow}{deny}{review}{busy && <Answering r={r} />}</row>;
}

/** A request as a card (Home's newest, the Needs you page's selected): who asks, what for and of
 * what, and what answers it. */
export function NeedCardView({ c }: { c: NeedCard }) {
  const r = c.request;
  return (
    <col key={`home-needs-card-${requestId(r)}`} w="full" px={18} py={16} gap={10} radius={16} fill="surface" border="activity-attention" borderWidth={1.5}
      shadow="disco-glow" role="region" label={c.title}>
      <row w="full" gap={14} align="center">
        <Avatar {...(c.avatar !== undefined ? { avatar: c.avatar } : { initials: "!" })} size={36} />
        <col grow={1} minW={0} gap={3}>
          <text size={14.5} weight={600} color="text" wrap>{c.title}</text>
          {c.detail !== "" && <text size={13} color="text-secondary" wrap>{c.detail}</text>}
          {c.chips.length > 0 && (
            <row gap={6} pt={2}>
              {c.chips.map((chip) => (
                <row h={22} px={8} center radius={7} fill="selection"><text size={12} weight={500} color="text-secondary" noWrap>{chip}</text></row>
              ))}
            </row>
          )}
        </col>
        <RequestActions r={r} title={c.title} layout="card" />
      </row>
      {r.busy !== undefined && <Answering r={r} />}
      {r.error !== undefined && <AnswerError why={r.error} />}
    </col>
  );
}
