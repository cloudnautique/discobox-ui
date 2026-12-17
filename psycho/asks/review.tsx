// Review in the pane (Act 6 SPEC §5, boards 26 and 31), from src/ui/psycho/review.rs: the retired
// approval sheet's model, checks and words, drawn as the Needs you page's right side. The text
// fields and the consent text stay Rust (`slot`); the pickers are Rust popups.
//
// Every confirming button is keyed by what it would send (`bound`), so a press begun before the
// request, its context or the choices changed lands on nothing; Rust checks the same again.
import { send } from "../send";
import type { Child } from "@rune/ui";
import type { ReviewBody, ReviewMenu, ReviewModel, ReviewOptions, ReviewPicker, ReviewToggle } from "../model";
import { T } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { Avatar } from "../kit/avatar";
import { Disclosure, Toggle } from "../kit/form";
import { Hairline } from "../kit/rows";

/** The label column's width. */
const LABEL_WIDTH = 150;
/** The narrowest a value goes beside its label; narrower, it goes beneath it. */
const VALUE_MIN = 240;

const toggle = (t: ReviewToggle) => () => send.asks({ op: "toggle", toggle: t });

function Picker({ picker, menu }: { picker: ReviewPicker; menu: ReviewMenu }) {
  const keys: Record<ReviewPicker, string> = {
    secret: "review-secret", certificate: "review-certificate", duration: "review-duration",
    delivery: "review-delivery", existing: "review-existing", scope: "review-scope",
  };
  return (
    <Button variant="menu" key={keys[picker]} title={menu.title} disabled={menu.disabled}
      opacity={menu.disabled ? 0.5 : 1} onPress={() => send.asks({ op: "menu", picker })} />
  );
}

/** A label on the left and what it is on the right. */
function Line({ label, children }: { label: string; children: Child }) {
  return (
    <row w="full" gap={12} align="start" py={6} wrap>
      <col w={LABEL_WIDTH} pt={3}><text size={13} color="text-secondary" wrap>{label}</text></col>
      <col grow={1} minW={VALUE_MIN} gap={6}>{children}</col>
    </row>
  );
}

function Options({ o, bound }: { o: ReviewOptions; bound: string }) {
  return (
    <col w="full" gap={4}>
      <Disclosure name="review-options" title="More options" open={o.open} onPress={toggle("options")} />
      {o.open && (
        <col w="full" pl={18} gap={4}>
          {o.allowUse !== undefined && (
            <Toggle name="review-use" title="Allow use" on={o.allowUse} disabled={false} onPress={toggle("use")} />
          )}
          {o.allowSharing !== undefined && (
            <Toggle name="review-share" title="Allow sharing" on={o.allowSharing} disabled={false} onPress={toggle("sharing")} />
          )}
          <Line label="Delivery"><row><Picker picker="delivery" menu={o.delivery} /></row></Line>
          <Line label="Existing access"><row><Picker picker="existing" menu={o.existing} /></row></Line>
          <Line label="Scope"><row><Picker picker="scope" menu={o.scope} /></row></Line>
        </col>
      )}
      <Line label="Effect on existing access"><text size={13} color="text" wrap selectable>{o.effect}</text></Line>
      {o.keepExisting !== undefined && (
        <row>
          <Button key={`review-keep-existing${o.keepExisting}`} variant="secondary" title="Keep existing access and add requested use"
            onPress={() => send.asks({ op: "keepExisting", bound })} />
        </row>
      )}
    </col>
  );
}

function Body({ b, bound }: { b: ReviewBody; bound: string }) {
  if (b.is === "consent") {
    return (
      <col w="full" gap={10}>
        <slot name="review-consent" />
        {b.refresh && <Line label="Token"><slot name="review-token" /></Line>}
      </col>
    );
  }
  if (b.is === "trust") {
    return (
      <col w="full" gap={2}>
        <Line label="Certificate"><row><Picker picker="certificate" menu={b.certificate} /></row></Line>
        {b.fingerprint !== undefined && (
          <Line label="Fingerprint"><wrapAnywhere font="mono-caption" color="text" selectable>{b.fingerprint}</wrapAnywhere></Line>
        )}
        <row pt={4}>
          <Toggle name="review-checked" title="I reviewed the certificate and trust this host." on={b.checked} disabled={false}
            onPress={toggle("checked")} />
        </row>
      </col>
    );
  }
  const creating = b.creating;
  return (
    <col w="full" gap={2}>
      <Line label={b.heading}>
        <wrapAnywhere font="mono-caption" color="text-secondary" selectable>{b.access}</wrapAnywhere>
      </Line>
      <Line label="Credential">
        <row w="full" gap={12} align="center">
          <Picker picker="secret" menu={b.secret} />
          <box grow={1} />
          {b.github && <Link k="review-github-accounts" onPress={() => send.asks({ op: "githubAccounts" })}>GitHub accounts…</Link>}
        </row>
        {b.policy && (
          <text {...T.caption} wrap>
            Only the requested policy is sent. This answer creates no future auto-approval rule and changes no stored credential limits.
          </text>
        )}
        {creating !== undefined && (
          <col w="full" gap={8} pt={4}>
            <slot name="review-secret-name" />
            <slot name="review-token" />
            <row>
              <Button key={`review-create-secret${creating}`} variant="primary" title="Create credential"
                onPress={() => send.asks({ op: "createSecret", bound: creating })} />
            </row>
          </col>
        )}
      </Line>
      {b.options !== undefined && <Options o={b.options} bound={bound} />}
    </col>
  );
}

function Footer({ r }: { r: ReviewModel }) {
  const answer = (deny: boolean) => () => send.asks({ op: "answer", deny, bound: r.bound });
  return (
    <col w="full" gap={8}>
      {r.note !== undefined && <text {...T.caption} wrap>{r.note}</text>}
      <row w="full" gap={8} align="center" wrap>
        <row gap={8} align="center">
          <Button key="review-later" variant="ghost" title="Later" {...(r.later ? {} : { onPress: () => send.asks({ op: "later" }) })} />
          {r.reload !== undefined && (
            <Button key="review-reload" variant="ghost" title="Reload" {...(r.reload ? {} : { onPress: () => send.asks({ op: "reload" }) })} />
          )}
        </row>
        <box grow={1} />
        {r.supported && (
          <row gap={8} align="center">
            <Button key={`review-deny${r.bound}`} variant="secondary" title={r.deny.title}
              {...(r.deny.disabled ? {} : { onPress: answer(true) })} />
            <Button key={`review-approve${r.bound}`} variant="primary" title={r.approve.title}
              {...(r.approve.disabled ? {} : { onPress: answer(false) })} />
          </row>
        )}
      </row>
    </col>
  );
}

/** The request being reviewed: who asks and why, what it would grant, and the answer. */
export function ReviewView({ r }: { r: ReviewModel }) {
  return (
    <col key={`review-${r.host}-${r.kind}-${r.id}`} w="full" grow={1} minH={0} gap={0} role="region" label={r.title}>
      <col w="full" grow={1} minH={0} gap={14} scrollY>
        <row w="full" gap={14} align="center">
          <Avatar {...(r.avatar !== undefined ? { avatar: r.avatar } : { initials: "!" })} size={40} />
          <col grow={1} minW={0} gap={3}>
            <text size={17} weight={600} color="text" wrap role="heading" label={r.title}>{r.title}</text>
            {r.detail !== "" && <text size={13} color="text-secondary" wrap>{r.detail}</text>}
          </col>
        </row>
        <col w="full" px={16} py={12} radius={10} fill="hover">
          <text size={13.5} color="text" wrap selectable>{r.reason}</text>
        </col>
        {r.loading && <spinner size={18} />}
        {r.error !== undefined && <text size={13} color="danger" wrap>{r.error}</text>}
        {!r.supported && <text size={13} color="text-secondary" wrap>Request needs a compatible client</text>}
        {r.supported && (
          <col w="full" gap={2}>
            {r.facts.map((f) => (
              <Line label={f.label}><text size={13} color="text" wrap selectable>{f.value}</text></Line>
            ))}
            <Hairline />
            <Body b={r.body} bound={r.bound} />
            {r.duration !== undefined && (
              <Line label="Duration">
                <row><Picker picker="duration" menu={r.duration} /></row>
                {r.custom && <slot name="review-seconds" />}
              </Line>
            )}
            {r.fullRequest && (
              <Disclosure name="review-full" title="Full request" open={r.full !== undefined} onPress={toggle("full")} />
            )}
            {r.full !== undefined && (
              <col w="full" px={12}><wrapAnywhere font="mono-caption" color="text-secondary" selectable>{r.full}</wrapAnywhere></col>
            )}
          </col>
        )}
      </col>
      <col w="full" pt={12}>
        <Hairline />
        <col w="full" pt={12}><Footer r={r} /></col>
      </col>
    </col>
  );
}
