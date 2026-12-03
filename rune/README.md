# Discobox (Rune)

A native Discobox client for macOS, Windows and Linux, built on
[Rune](https://github.com/anomalyco/rune). It rebuilds the experience of the
SwiftUI app in this repository (`../Sources`, macOS only) as one cross-platform
app that feels native on each OS, with its keybindings, menus and settings.

It lives on the `rune` branch, in this folder, and builds on its own: run
`cargo` from `rune/`. CI is `.github/workflows/rune.yml`. Every run uploads
Linux, macOS and Windows builds as workflow artifacts, and a `rune-v*` tag
publishes them as a pre-release. The Swift app's workflow and `v*` tags are
untouched.

- `docs/UX-SPEC.md` is the behavioural reference: every screen, string, key and
  cadence of discobox-ui, with the Windows/Linux equivalents in §7.
- `docs/WIRE.md` covers the server's routes, the terminal attach protocol and the
  event stream.
- `docs/PARITY.md` is the work queue: each slice and what is left.

## Run

```sh
cargo run                                  # the server the discobox CLI would use, plus its other servers
cargo run -- --server lab                  # a named server from the CLI's servers.json, or an address
cargo run -- --demo                        # offline fixtures; safe to click anything
cargo test
RUNE_SYSTEM_FONTS=off cargo run -- --snap out.png --scene dark --settle   # headless PNG of a scene
cargo run -- --probe                       # print each configured computer's boxes and exit
```

The app reads the CLI's `servers.json` and iroh relay settings. Rune keeps its
enrolled peer identity in Keychain on macOS, Credential Manager on Windows,
or the desktop Secret Service on Linux. If the store has no Discobox identity,
Rune imports the existing CLI key when present so an existing enrollment works.
The CLI keeps using its own file, which Rune can read when the secure store is
unavailable. A fresh Rune identity stays in the secure store. App preferences
go in `desktop.json`.

Scenes for `--snap`: `demo`, `dark`, `light`, `archived`, `parents`,
`two-computers`, `recovering`, `services`, `service-rail`, `desktop`.

On Ubuntu, install `libxkbcommon-dev`, `libwebkit2gtk-4.1-dev` and `libdbus-1-dev` to build.
Linux uses WebKitGTK 4.1 for the Desktop viewer and a Vulkan driver to render Rune.
Mesa’s lavapipe is sufficient for headless snapshots. `DISCOBOX_IROH_LOG=debug` logs the
network layer to stderr.

Native banners use the desktop notification service on Linux. On macOS they
require an app bundle. Windows toasts require a Start menu shortcut registered
with the AppUserModelID `Discobox.Desktop`.

## Shape

| Path | What it holds |
|---|---|
| `src/main.rs` | Startup, the computers to open, key routing, scenes. |
| `src/app.rs` | All state and everything that changes it: connections, recovery, polling cadence, selection, filters, grouping, box actions, terminal details. There's no drawing here, and it's unit-tested. |
| `src/ui/` | Views. Each one takes the state and the palette and returns elements. Handlers change `State`. |
| `src/client/` | The boundary to a server. `ApiClient` speaks the REST API, and `DemoClient` serves fixtures. |
| `src/net/` | Endpoints, transports (local socket, named pipe, HTTPS, iroh), the CLI's config files, peer identities. |
| `src/keys.rs` | App shortcuts and leader (Ctrl-A) commands, with defaults per OS and validation. |
| `src/prefs.rs` | Persisted preferences. |
| `src/jobs.rs` | Worker threads; their answers land in `poll` on the UI thread. |
| `src/theme.rs` | The Studio palette and type scale. |

Rune is pre-release and pinned to one revision in `Cargo.toml`. Bump the
dependency and every `[patch.crates-io]` line together.

## Licences

JetBrains Mono is bundled under the SIL OFL (`assets/fonts/OFL.txt`). Icons are
from Lucide (ISC).


### Editor launch and box links

Use the workspace’s Editor menu to open VS Code or Zed with the installed Discobox CLI. The
app prompts for SSH alias setup and asks before starting a stopped box.

Use **File → Register Box Links** to make Rune the system handler for `discobox://` links.
On macOS run the packaged `Discobox.app`. For a local macOS build, run
`bash packaging/bundle-macos.sh target/debug/discobox target/Discobox.app` after building.
On Linux registration writes a desktop entry and uses `xdg-mime` to set the default handler.
On Windows it registers the current executable for the signed-in user. **File → Open Box Link…**
also accepts a link directly. Links resolve against connected computers.
