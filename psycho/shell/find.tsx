// Finding boxes in the sidebar: the search field with the filter menu's button, a chip for each
// filter that is on, and the groups the list can be put in (`FindModel` in src/ui/psycho/find.rs).
import { dispatch } from "@app";
import type { IconName } from "@rune/ui";
import type { Child } from "@rune/ui";
import type { BoxGroup, FindModel, GroupKind } from "../model";
import { Button } from "../kit/buttons";
import { Empty } from "../kit/empty";
import { Pill } from "../kit/indicators";
import { GroupRow } from "../kit/rows";
import { T } from "../kit/text";

const GROUP_ICONS: Record<GroupKind, IconName> = { repository: "folder", harness: "terminal", state: "circle", tag: "tag" };

export function Find({ f }: { f: FindModel }) {
  return (
    <col key="side-find" w="full" gap={6}>
      <row w="full" gap={4} align="center">
        <box grow={1} minW={0}><slot name="side-search" /></box>
        <Button variant="icon" key="side-filter" glyph="filter" help="Filter and group boxes" on={f.active}
          onPress={() => dispatch({ type: "boxes", action: { kind: "filterMenu" } })} />
      </row>
      {(f.state !== undefined || f.tags.length > 0) && (
        <row key="side-filters" w="full" gap={4} align="center" wrap>
          {f.state !== undefined && (
            <Pill variant="removable" k="side-filter-state" text={f.state}
              onRemove={() => dispatch({ type: "boxes", action: { kind: "removeFilter" } })} />
          )}
          {f.tags.length > 0 && <text {...T.caption} weight={600}>{f.matchAll ? "All:" : "Any:"}</text>}
          {f.tags.map((tag) => (
            <Pill variant="removable" k={`side-filter-tag-${tag}`} glyph="tag" text={tag}
              onRemove={() => dispatch({ type: "boxes", action: { kind: "removeFilter", tag } })} />
          ))}
        </row>
      )}
    </col>
  );
}

export function NoMatch({ f }: { f: FindModel }) {
  return (
    <Empty variant="centered" title="No matching boxes">
      <Button key="side-clear-filters" title="Clear filters" onPress={() => dispatch({ type: "boxes", action: { kind: "clearFilters" } })} />
      {f.scoped && <Button key="side-show-all" title="Show all computers" onPress={() => dispatch({ type: "boxes", action: { kind: "showAllComputers" } })} />}
    </Empty>
  );
}

/** A group's header, which folds it, and its boxes. While the list is narrowed it stays open. */
export function Group(p: { g: BoxGroup; fixed: boolean; children?: Child }) {
  const g = p.g;
  const slash = g.kind === "repository" ? g.name.lastIndexOf("/") : -1;
  const fold = p.fixed ? {} : { onPress: () => dispatch({ type: "boxes", action: { kind: "toggleGroup", name: g.name } }) };
  return (
    <col key={`side-group-${g.name}`} w="full" gap={2}>
      <GroupRow k={`side-group-head-${g.name}`} glyph={GROUP_ICONS[g.kind]} owner={g.name.slice(0, slash + 1)}
        name={g.name.slice(slash + 1)} count={g.count} open={g.open} needs={g.needs} {...fold} />
      {p.children}
    </col>
  );
}
