// The inspector beside the selected box: the Services, Box and Tags sections. Rust hands
// `inspector(view, model)` a typed snapshot of what it shows (`InspectorModel`, built by
// src/ui/psycho/inspector.rs), and the script asks for changes with `dispatch(action)`; Rust
// decodes each into its `Action` enum before it touches State. Copy is verbatim from the Rust
// view this replaced.
import { dispatch } from "@app";
import type { InspectorModel, Section } from "../model";
import { CALLOUT_MEDIUM, CALLOUT_SECONDARY, HEADLINE, Hairline, IconButton, Segmented } from "../widgets";
import { Services } from "./services";

const SECTIONS = [["services", "Services"], ["box", "Box"], ["tags", "Tags"]] as const satisfies readonly (readonly [Section, string])[];

function BoxFacts({ m }: { m: InspectorModel }) {
  return (
    <col key="inspector-body" w="full" pad={14} gap={14}>
      <text {...HEADLINE}>Details</text>
      {m.description !== undefined && <text {...CALLOUT_SECONDARY}>{m.description}</text>}
      <col gap={10}>
        {m.facts.map((fact) => (
          <col gap={2}>
            <text size={10.5} color="text-tertiary">{fact.label}</text>
            <text size={12} color="text" maxLines={2}>{fact.value}</text>
          </col>
        ))}
      </col>
    </col>
  );
}

function Tags({ m }: { m: InspectorModel }) {
  return (
    <col w="full" pad={14} gap={10}>
      {m.tags.length === 0 && <text {...CALLOUT_SECONDARY}>No tags</text>}
      {m.tags.map((tag) => (
        <row gap={8}>
          <text {...CALLOUT_MEDIUM}>{tag.key}</text>
          <spacer />
          <text {...CALLOUT_SECONDARY} selectable>{tag.value}</text>
        </row>
      ))}
    </col>
  );
}

export function inspector(_view: unknown, m: InspectorModel) {
  return (
    <col key="inspector" w={300} h="full" minH={0} fill="surface">
      <row gap={6} pad={8} align="center">
        <Segmented key="inspector-section" options={SECTIONS} selected={m.section}
          pick={(section) => dispatch({ type: "setSection", section })} />
        <IconButton key="close-inspector" glyph="x" help="Close inspector" onPress={() => dispatch({ type: "closeInspector" })} />
      </row>
      <Hairline />
      <col grow={1} minH={0} scrollY>
        {m.section === "box" ? <BoxFacts m={m} /> : m.section === "tags" ? <Tags m={m} /> : <Services m={m.services} />}
      </col>
    </col>
  );
}
