# Discobox (Rune)

A native Discobox client for macOS, Windows and Linux, built on
[Rune](https://github.com/anomalyco/rune). It rebuilds the UX of
`cloudnautique/discobox-ui` (SwiftUI) feature by feature; `docs/UX-SPEC.md` is
the reference and §8 is the build order.

## Shape

- `src/client/`: the boundary to a server. `CompanionClient` runs
  `discobox-desktop-bridge` (from discobox-ui's `Companion/`), one process per
  request, JSON over stdio. `DemoClient` serves offline fixtures.
- `src/app.rs`: state and what changes it (connection, recovery, polling,
  filters, grouping, box actions). No drawing; unit-tested.
- `src/jobs.rs`: worker threads whose answers land in `poll`.
- `src/ui/`: views. `src/theme.rs`: the Studio palette and type scale.

## Run

```sh
cargo run -- --demo                       # offline fixtures
DISCOBOX_DESKTOP_BRIDGE=/path/to/discobox-desktop-bridge cargo run
cargo test
# headless, no window: render a scene to PNG
RUNE_SYSTEM_FONTS=off cargo run -- --snap out.png --scene dark --settle
```

Linux needs `libxkbcommon-dev` to build and a Vulkan driver (Mesa's lavapipe is
enough for headless snapshots).

Fonts: JetBrains Mono is bundled under the SIL OFL (`assets/fonts/OFL.txt`).
Icons are Lucide (ISC).
