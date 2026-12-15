// The inspector beside the selected box: the Services, Box and Tags sections. Rust hands
// `inspector(view, model)` a typed snapshot of what it shows (`InspectorModel`, built by
// src/ui/psycho/inspector.rs), and the script asks for changes with `dispatch(action)`; Rust
// decodes each into its `Action` enum before it touches State. Copy is verbatim from the Rust
// view this replaced.
import { dispatch } from "@app";
import type { InspectorModel, Section } from "../model";
import { BoxFacts, Tags } from "./facts";
import { Services } from "./services";
import { Button } from "../kit/buttons";
import { Hairline } from "../kit/rows";

const SECTIONS: readonly Section[] = ["services", "box", "tags"];
const TITLES = ["Services", "Box", "Tags"];

export function inspector(_view: unknown, m: InspectorModel) {
  return (
    <col key="inspector" w={300} h="full" minH={0} fill="surface">
      <row gap={6} pad={8} align="center">
        <segmented name="inspector-section" options={TITLES} selected={SECTIONS.indexOf(m.section)} grow={1}
          onPick={({ index }) => {
            const section = SECTIONS[index];
            if (section !== undefined) dispatch({ type: "setSection", section });
          }} />
        <Button variant="icon" key="close-inspector" glyph="x" help="Close inspector" onPress={() => dispatch({ type: "closeInspector" })} />
      </row>
      <Hairline />
      {/* The Rust view scrolls the section's body itself, and keys it in the Box section. */}
      <col {...(m.section === "box" ? { key: "inspector-body" } : {})} grow={1} minH={0} scrollY>
        {m.section === "box" ? <BoxFacts facts={m.facts} description={m.description} /> : m.section === "tags" ? <Tags tags={m.tags} /> : <Services m={m.services} />}
      </col>
    </col>
  );
}
