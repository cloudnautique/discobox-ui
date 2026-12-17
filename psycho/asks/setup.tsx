// GitHub setup inside a review (Act 6 SPEC §5, boards 29 and 30), from src/ui/psycho/review_setup.rs.
// Settings ▸ Credentials' own setup (../settings/github.tsx), with the same steps and words, in the
// review's place. The request stays on top, with *Back to it*. Signing in picks the new login for the
// request when it fits it, but nothing is approved here: that is the review's button, as always.
import { send } from "../send";
import type { IdentityAction, SetupConnected, SetupModel } from "../model";
import { CAPTION, HEADLINE } from "../kit/text";
import { Button, Link } from "../kit/buttons";
import { Avatar } from "../kit/avatar";
import { Dot } from "../kit/indicators";
import { Hairline } from "../kit/rows";
import { AppSetup, Device, TokenForm } from "../settings/github";

const act = (action: IdentityAction) => send.asks({ op: "identity", action });
const back = () => send.asks({ op: "leaveSetup", cancel: false });

function Connected({ c }: { c: SetupConnected }) {
  return (
    <col key="setup-connected" w="full" pad={14} gap={8} radius={8} fill="canvas" border="accent" borderWidth={1}>
      <row gap={8} align="center"><Dot size={7} radius={4} color="success" /><text {...HEADLINE}>{`Connected as ${c.login}`}</text></row>
      <text {...CAPTION} wrap role="status" label={c.text}>{c.text}</text>
      {c.reading ? <spinner size={16} /> : <row><Button key="setup-back-to-request" variant="primary" title="Back to the request" onPress={back} /></row>}
    </col>
  );
}

export function SetupView({ s }: { s: SetupModel }) {
  const g = s.github;
  const flow = g.flow;
  return (
    <col key="review-setup" w="full" grow={1} minH={0} gap={0} role="region" label="Set up GitHub">
      <row key="setup-banner" w="full" px={12} py={9} gap={10} align="center" radius={10} fill="selection">
        <row key="setup-back-icon" w={22} h={22} center radius={5} hover="hover" cursor="pointer" focusable role="button" label="Back to it" onPress={back}>
          <text size={16} color="text-secondary">‹</text>
        </row>
        <Avatar {...(s.avatar !== undefined ? { avatar: s.avatar } : { initials: "!" })} size={22} />
        <text size={13.5} weight={500} color="text" grow={1} minW={0} noWrap truncate>{s.waiting}</text>
        <Link k="setup-back" onPress={back}>Back to it</Link>
      </row>
      <col w="full" grow={1} minH={0} gap={14} pt={16} scrollY>
        {s.connected !== undefined
          ? <Connected c={s.connected} />
          : (
            <>
              {g.app !== "closed" && <AppSetup m={g} act={act} />}
              {flow !== undefined && flow.stage !== "connected" && <Device f={flow} m={g} act={act} />}
              {g.tokenForm && <TokenForm bind={g.tokenBind} act={act} />}
              {g.tokenForm && s.tokenReach !== "" && <text key="setup-token-reach" {...CAPTION} wrap>{s.tokenReach}</text>}
            </>
          )}
        {g.error !== undefined && <text key="setup-error" {...CAPTION} color="accent" wrap>{g.error}</text>}
      </col>
      {s.connected === undefined && (
        <col w="full" pt={12}>
          <Hairline />
          <row w="full" pt={12} gap={12} align="center">
            <Button key="setup-cancel" variant="ghost" title="Cancel" onPress={() => send.asks({ op: "leaveSetup", cancel: true })} />
            <text size={13} color="text-secondary" grow={1} textAlign="end" wrap>{s.then}</text>
          </row>
        </col>
      )}
    </col>
  );
}
