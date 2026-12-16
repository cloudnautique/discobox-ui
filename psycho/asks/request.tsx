// What answers a request, wherever it is drawn (src/ui/psycho/asks.rs): Allow once, Deny and
// Review. A request that isn't a repository-scoped GitHub one has Review only, which opens the
// sheet.
import { send } from "../send";
import type { RequestCard } from "../model";
import { T } from "../kit/text";
import { Button } from "../kit/buttons";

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
