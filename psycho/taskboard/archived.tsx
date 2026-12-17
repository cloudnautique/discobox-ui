// Archived boxes, which the server purges a day after they were archived: each with when, Restore
// and Purge, and ticks for purging several. The list that shows them says which boxes *Select all*
// and *Purge N* act on (`pickAll`, `purge`), since only what it shows may be ticked or purged.
import { send } from "../send";
import type { ArchivedRow, ArchivedSection } from "../model";
import { T } from "../kit/text";
import { Link } from "../kit/buttons";
import { SectionHeader } from "../kit/rows";

/** One archived box: when it will be purged, and Restore and Purge for it. */
function ArchivedBox(p: { r: ArchivedRow; k: string; on: "sidebar" | "canvas" }) {
  const r = p.r;
  const k = `${r.item.key.host}-${r.item.key.box}`;
  const pick = () => send.boxes({ op: "pickArchived", key: r.item.key });
  return (
    <row key={`${p.k}-archived-${k}`} w="full" px={8} py={6} gap={8} align="start" radius={7}
      fill={r.picked ? "surface" : p.on} border={r.picked ? "border" : p.on} borderWidth={1}
      opacity={r.item.reachable ? 1 : 0.6}>
      <semantics role="option" checked={r.picked}>
        <row key={`${p.k}-archived-pick-${k}`} w={16} h={16} center radius={4} fill={r.picked ? "accent" : "surface"}
        border={r.picked ? "accent" : "border"} borderWidth={1}
        label={`Select ${r.item.name} for purge`} cursor="pointer" focusable onPress={pick}>
        {r.picked && <text size={10} weight={700} color="on-accent">✓</text>}
      </row>
      </semantics>
      <col grow={1} minW={0} gap={2}>
        <text size={12.5} weight={500} color="text" noWrap truncate>{r.item.name}</text>
        <text {...T.caption} wrap>{r.note}</text>
        <row gap={12} pt={2}>
          {r.canRestore && (
            <Link k={`${p.k}-archived-restore-${k}`} onPress={() => send.boxes({ op: "confirm", key: r.item.key, action: "unarchive" })}>Restore</Link>
          )}
          {r.canPurge && (
            <Link k={`${p.k}-archived-purge-${k}`} onPress={() => send.boxes({ op: "confirm", key: r.item.key, action: "purge" })}>Purge</Link>
          )}
        </row>
      </col>
    </row>
  );
}

/** *Archived · N*, folded by default: `k` keys its nodes (`side`, `taskboard`), `on` is what it
 *  is drawn on; `fixed` (while a
 *  search narrows the list) keeps it open, with a plain header. */
export function Archived(p: { k: string; on: "sidebar" | "canvas"; a: ArchivedSection; fixed: boolean; pickAll: () => void; purge: () => void }) {
  const a = p.a;
  if (a.rows.length === 0) return <col key={`${p.k}-archived`} />;
  const toggle = { k: `${p.k}-archived-toggle`, label: `Archived, ${a.rows.length}`, open: a.open, onPress: () => send.boxes({ op: "toggleArchived" }) };
  return (
    <col key={`${p.k}-archived`} gap={2} w="full">
      <SectionHeader title={`Archived · ${a.rows.length}`} {...(p.fixed ? {} : { fold: toggle })}>
        {a.open && a.picked > 0 && a.purgeLabel.length <= 9 && (
          <Link k={`${p.k}-archived-purge-picked`} onPress={p.purge}>{a.purgeLabel}</Link>
        )}
        {a.open && a.picked === 0 && a.rows.length > 1 && (
          <Link k={`${p.k}-archived-pick-all`} onPress={p.pickAll}>Select all</Link>
        )}
      </SectionHeader>
      {a.open && a.picked > 0 && a.purgeLabel.length > 9 && (
        <row px={8} pb={2}>
          <Link k={`${p.k}-archived-purge-picked`} onPress={p.purge}>{a.purgeLabel}</Link>
        </row>
      )}
      {a.open && a.rows.map((r) => <ArchivedBox r={r} k={p.k} on={p.on} />)}
    </col>
  );
}
