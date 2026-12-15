// The services rail: the open box's ports while the side panel is collapsed. Rust says what each
// port is and what a press does (src/ui/psycho/rail.rs); this file only lays them out.
import { dispatch } from "@app";
import type { RailModel } from "../model";
import { Button } from "../kit/buttons";

export function servicesRail(_view: unknown, m: RailModel) {
  return (
    <col key="service-rail" w="full" h="full" minH={0} fill="surface">
      <col w="full" pad={4}>
        <Button variant="rail" key="rail-expand" glyph="panel" label="Open inspector"
          help={m.shortcut === "" ? "Open inspector" : `Open inspector (${m.shortcut})`}
          onPress={() => dispatch({ type: "shell", action: { what: "toggleInspector" } })} />
      </col>
      <col w="full" grow={1} minH={0} gap={4} px={4} pb={4} scrollY>
        {m.finding && <row key="rail-finding" w="full" h={36} center role="status" label="Finding ports…"><spinner size={14} /></row>}
        {m.error !== undefined && (
          <Button variant="rail" key="rail-error" glyph="alert" label={m.error} help={m.error} onPress={() => dispatch({ type: "railServices" })} />
        )}
        {m.ports.map((p) => (
          <contextMenu menu="port" port={p.port} udp={p.udp}>
            <Button variant="rail" key={`rail-${p.port}-${p.udp}${p.bind}`} glyph={p.desktop ? "monitor" : p.udp ? "network" : "globe"}
              label={p.label} help={p.help} {...(p.desktop ? {} : { caption: String(p.local) })}
              onPress={() => dispatch({ type: "railPort", port: p.port, udp: p.udp })} />
          </contextMenu>
        ))}
      </col>
    </col>
  );
}
