// The harness usage shelf at the foot of the sidebar. Rust works out every label and the bar
// fractions (src/ui/psycho/usage.rs); this file lays them out. The resize handle is a Rust host
// node, because drags stay in Rust. Copy is verbatim from the Rust view this replaced.
import { dispatch } from "@app";
import type { IconName } from "@rune/ui";
import type { ComputerCard, UsageShelfModel } from "../model";
import { CAPTION, CAPTION_SEMIBOLD } from "../kit/text";
import { Button } from "../kit/buttons";
import { Card } from "../kit/cards";
import { Hairline, UsageMeter } from "../kit/rows";

function ComputerQuota({ card }: { card: ComputerCard }) {
  return (
    <Card variant="quota" key={`quota-${card.name}`}>
      <text {...CAPTION_SEMIBOLD}>{card.name}</text>
      {card.delayed !== undefined && <text {...CAPTION_SEMIBOLD} color="warning" help={card.delayed}>Refresh delayed</text>}
      {card.readings.map((reading) => [
        <row gap={5} align="center">
          <text {...CAPTION_SEMIBOLD} truncate>{reading.name}</text>
          <spacer />
          <text {...CAPTION}>{reading.age}</text>
        </row>,
        reading.bars.map((bar) => <UsageMeter variant="shelf" {...bar} />),
      ])}
      {card.empty !== undefined && <text {...CAPTION}>{card.empty}</text>}
    </Card>
  );
}

export function usageShelf(_view: unknown, m: UsageShelfModel) {
  const chevron: IconName = m.expanded ? "chevron-down" : "chevron-right";
  return (
    <col key="harness-usage" w="full">
      <Hairline />
      {m.expanded && <usageResize />}
      <row h={34} px={10} gap={5} align="center">
        <row key="toggle-harness-usage" grow={1} minW={0} gap={6} align="center" focusable role="button"
          label="Harness usage" onPress={() => dispatch({ type: "toggleUsage" })}>
          <icon size={10} color="text-secondary">{chevron}</icon>
          <text {...CAPTION_SEMIBOLD} truncate>Harness usage</text>
          <text {...CAPTION} truncate>{m.computersLabel}</text>
        </row>
        {m.reading && <spinner size={12} />}
        <Button key="usage-details" title="Details…" onPress={() => dispatch({ type: "usageDetails" })} />
      </row>
      {m.expanded && (
        <col gap={6} px={10} pb={8} maxH={m.maxHeight} scrollY>
          {m.cards.length === 0 && <text {...CAPTION} wrap>Connect a computer to see harness usage.</text>}
          {m.cards.map((card) => <ComputerQuota card={card} />)}
        </col>
      )}
    </col>
  );
}
