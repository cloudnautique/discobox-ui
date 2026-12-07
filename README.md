# Discobox

Discobox is a native client for macOS, Windows, and Linux, built on
[Rune](https://github.com/anomalyco/rune). The macOS SwiftUI app lives on the
[`swift` branch](https://github.com/cloudnautique/discobox-ui/tree/swift).

## Build, run, and test

Install the stable Rust toolchain. On Ubuntu, install the libraries needed by
the Desktop viewer and the Linux renderer.

```sh
sudo apt-get install pkg-config libglib2.0-dev libxkbcommon-dev libwebkit2gtk-4.1-dev libdbus-1-dev
```

Run these commands from the repository root.

```sh
cargo build
cargo run -- --demo
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Demo mode uses offline fixtures. To render a headless scene, write the PNG
under the ignored `target/` directory.

```sh
mkdir -p target/snapshots
RUNE_SYSTEM_FONTS=off cargo run -- --demo --snap target/snapshots/dark.png --scene dark --settle
```

Other scenes include `light`, `archived`, `parents`, `two-computers`,
`recovering`, `services`, `service-rail`, and `desktop`. Linux needs a Vulkan
driver. Mesa's lavapipe works for headless rendering.

## Packages and desktop integration

The [Rune workflow](.github/workflows/rune.yml) tests Linux and Windows on code
pull requests and adds macOS when macOS-related files change. Code pushes to
`main`, manual runs, and `rune-v*` tags test all three platforms. Linux also
renders and uploads screenshots of every demo scene. Pushes to `main` and
manual runs upload packages. A `rune-v*` tag publishes the packages as a prerelease.

On macOS, build and open an app bundle to use native notifications and register
`discobox://` links.

```sh
cargo build --release
bash packaging/bundle-macos.sh target/release/discobox target/Discobox.app
```

Use **File → Register Box Links** to register the handler. On Linux this writes
a desktop entry and updates the default handler with `xdg-mime`. On Windows the
handler uses the executable's current location. Windows notifications require a
Start menu shortcut with the AppUserModelID `Discobox.Desktop`.

The workspace's **Editor** menu opens VS Code or Zed through the installed
Discobox CLI. The app prompts before setting up SSH aliases or starting a
stopped box.

## Configuration

Discobox reads the CLI's `servers.json` and iroh relay settings. It stores its
peer identity in Keychain on macOS, Credential Manager on Windows, or Secret
Service on Linux. An existing CLI key can be imported on first use. App
preferences live in `desktop.json`. Set `DISCOBOX_IROH_LOG=debug` to log iroh
activity to stderr.

## Development

- [Parity status](docs/PARITY.md) and [work list](docs/TODO.md)
- [SwiftUI behavior reference](docs/UX-SPEC.md)
- [Server wire protocols](docs/WIRE.md)
- [Development guidance](CLAUDE.md)
- [Onboarding design](docs/design/onboarding/README.md), and [Discobox UI Next](docs/design/onboarding/NEXT.md):
  that prototype as a separate macOS app, on sample data

App state lives in `src/app.rs` and `src/app/`. Views live in `src/ui/`.
The API and demo clients live in `src/client/`, with transports and identity
handling in `src/net/`. Keep the Rune dependency and all `[patch.crates-io]`
entries at the same pinned revision in `Cargo.toml`.

## Licenses

Discobox is [Apache 2.0 licensed](LICENSE). JetBrains Mono is bundled under the
[SIL Open Font License](assets/fonts/OFL.txt). Icons are from Lucide (ISC).
