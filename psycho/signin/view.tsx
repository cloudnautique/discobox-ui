// Signing a harness in (docs/design/new-shell/RESEARCH-8-10.md, item 8), from
// src/ui/psycho/signin.rs: the sign-in box's own terminal (Rust, in the `signin-terminal` slot)
// with what to do beside it. Nothing is saved until the person presses Save this sign-in.
import { dispatch } from "@app";
import type { SignInModel } from "../model";
import { Label, T } from "../kit/text";
import { Button } from "../kit/buttons";
import { Dot } from "../kit/indicators";
import { Header } from "../kit/rows";

const WHY = "Signing in happens in a task of its own, the way the command line does it. When the sign-in is done, you save it once and every manager and task that runs this harness has it. The task is removed afterwards.";

function Status({ m }: { m: SignInModel }) {
  return (
    <col key="signin-status" w="full" pad={14} gap={8} radius={10} fill="selection" border={m.phase === "ready" ? "accent" : "border"} borderWidth={1}>
      <row gap={8} align="center">
        {m.phase === "ready" ? <Dot color="accent" size={7} /> : <statusLight light="on" working animate={m.animate} />}
        <text size={13} weight={600} color="text" grow={1} minW={0} wrap>{m.status}</text>
      </row>
      {m.saves.length > 0 && m.phase === "ready" && (
        <col w="full" gap={2}>
          <Label>This saves</Label>
          <col key="signin-saves" w="full" gap={2} maxH={200} scrollY>
            {m.saves.map((line, i) => <text key={`signin-saves-${i}`} size={12} color="text" wrap>{line}</text>)}
          </col>
        </col>
      )}
      {m.cannotWatch && m.phase === "signing" && (
        <text {...T.caption} color="accent" wrap>This computer can’t tell when you have signed in. Finish in the terminal, then use Harness settings to save it.</text>
      )}
      {m.error !== undefined && <text key="signin-error" size={12} color="accent" wrap>{m.error}</text>}
      <row gap={8}>
        {m.canSave && <Button key="signin-save" variant="primary" onPress={() => dispatch({ type: "harness", action: { kind: "signInSave" } })} title="Save this sign-in" />}
        {m.canRetry && <Button key="signin-retry" variant="primary" onPress={() => dispatch({ type: "harness", action: { kind: "signInRetry" } })} title="Try again" />}
      </row>
    </col>
  );
}

export function signIn(_view: unknown, m: SignInModel) {
  return (
    <col key="signin" w="full" grow={1} minH={0} fill="canvas">
      <Header variant="session" title={`Sign ${m.harness} in`} subtitle="In a task of its own · nothing is saved until you say so">
      {m.canCancel && <Button key="signin-cancel" variant="ghost" onPress={() => dispatch({ type: "harness", action: { kind: "signInCancel" } })} title="Cancel" />}
      </Header>
      <row w="full" grow={1} minH={0}>
        <col grow={1} minW={0} h="full">
          <col grow={1} minH={0} w="full"><slot name="signin-terminal" /></col>
          <col w="full" px={14} py={10}><Status m={m} /></col>
        </col>
        <box w={1} h="full" fill="border" />
        <col w={290} h="full" pad={16} gap={14} scrollY>
          <col w="full" gap={6}>
            <Label>How it works</Label>
            <text {...T.caption} wrap>{WHY}</text>
          </col>
        </col>
      </row>
    </col>
  );
}
