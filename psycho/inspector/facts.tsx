// A box's facts and tags: what the separate Details view listed, now shown in the panel's Details
// section (and in the classic inspector's Box and Tags sections, so both say the same).
import type { Fact as BoxFact, Tag } from "../model";
import { CALLOUT_MEDIUM, CALLOUT_SECONDARY, HEADLINE } from "../kit/text";
import { Fact } from "../kit/rows";

export function BoxFacts({ facts, description, heading = true }: { facts: BoxFact[]; description?: string | undefined; heading?: boolean }) {
  return (
    <col w="full" pad={14} gap={14}>
      {heading && <text {...HEADLINE}>Details</text>}
      {description !== undefined && <text {...CALLOUT_SECONDARY}>{description}</text>}
      <col gap={10}>
        {facts.map((fact) => (
          <Fact variant="stacked" label={fact.label} value={fact.value} />
        ))}
      </col>
    </col>
  );
}

export function Tags({ tags }: { tags: Tag[] }) {
  return (
    <col w="full" pad={14} gap={10}>
      {tags.length === 0 && <text {...CALLOUT_SECONDARY}>No tags</text>}
      {tags.map((tag) => (
        <row gap={8}>
          <text {...CALLOUT_MEDIUM}>{tag.key}</text>
          <spacer />
          <text {...CALLOUT_SECONDARY} selectable>{tag.value}</text>
        </row>
      ))}
    </col>
  );
}
