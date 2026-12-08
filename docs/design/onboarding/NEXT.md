# Discobox UI Next

Discobox UI Next is the onboarding and managers prototype ([README](README.md)) packaged as a
macOS app of its own, so you can try it on your laptop next to Discobox. It is the Discobox Dev
build ([PSYCHOSCRIPT.md](../../PSYCHOSCRIPT.md#discobox-dev-edit-the-views-with-only-node)) with
`--features next-app` (`src/brand.rs`):

| | Discobox | Discobox UI Next |
| --- | --- | --- |
| Name | Discobox | Discobox UI Next |
| Bundle id | `ai.discobox.Rune` | `ai.discobox.Rune.next` |
| Settings, `servers.json`, `client.yaml` | `~/Library/Application Support/discobox` (shared with the CLI) | `~/Library/Application Support/discobox-ui-next` |
| Keychain entry for its identity | `ai.discobox.desktop.iroh` | `ai.discobox.Rune.next.iroh` |
| `discobox://` links | Opens them | Leaves them to Discobox: no URL schemes, no Register Box Links |
| Starts on | Your computers | Sample data |
| Scripts | Built in | Built in, or reloaded from `--psycho-dir` |

## What is real and what is fake

**By default everything is fake.** The app starts on the built-in demo computer, with the
onboarding prototype in front. Nothing reaches a server:

- the computer and its boxes, including the boxes managers and workers run in;
- managers, their factories, setup questions, assessments, reports and jobs;
- approvals, credentials and grants;
- the onboarding agent: no agent is installed or signed in (an API key you paste is kept only
  in the prototype's memory), and its conversation is scripted.

The sidebar says so at the bottom ("Prototype on sample data").

**`--live` connects to a real server, for the Boxes screen only.** It opens the classic window
and picks the server as the CLI does:

1. `--server`;
2. `$DISCOBOX_SERVER`;
3. the primary in Next's own `servers.json`;
4. this Mac's local Discobox server.

On a Mac running Discobox, that is usually your local server. Next keeps its own settings and
identity, so it never edits Discobox's or the CLI's. To use the CLI's `client.yaml` without
copying it, set `DISCOBOX_CLIENT_CONFIG_FILE=~/Library/Application\ Support/discobox/client.yaml`.
That window is the real app: starting, stopping or attaching to a box affects that box. Onboarding is off in
`--live`, so nothing in it can change a server. A notice says which mode you are in. `--demo`
always wins over `--live`.

## Build it

The workflow is [`next-build.yml`](../../../.github/workflows/next-build.yml). It never runs on
pushes or pull requests.

- **From a branch, before the workflow is on main:** push a `next-v*` tag on the commit to
  build. GitHub only offers Run workflow for workflows on the default branch, so the tag is the
  way to build from `feat/discobox-ui-next` today:

  ```sh
  git tag next-v0.1 origin/feat/discobox-ui-next && git push origin next-v0.1
  ```

- **Once the workflow is on main:** Actions › **Discobox UI Next** › **Run workflow**, with a
  branch, tag or commit, or `gh workflow run next-build.yml -f ref=feat/discobox-ui-next`.

A cold build takes about 25 minutes; later ones reuse the cache.

## Download and open it

Open the run and download `discobox-ui-next-macos-arm64-<commit>.zip` under Artifacts (kept 30
days), or:

```sh
gh run download --repo cloudnautique/discobox-ui -n discobox-ui-next-macos-arm64-<commit>
```

The app is signed ad hoc, not with a Developer ID, and isn't notarized, so macOS refuses the
first launch of a downloaded copy. Clear the quarantine once:

```sh
xattr -dr com.apple.quarantine "Discobox UI Next.app"
```

Or Control-click it and choose Open. On recent macOS, try once, then System Settings › Privacy
& Security › Open Anyway. Double-clicking runs the built-in scripts on sample data.

## Iterate on the TSX with only Node

Check out the commit the app was built from, then run it against your `psycho/` folder:

```sh
"Discobox UI Next.app/Contents/MacOS/discobox" --psycho-dir ~/src/discobox-ui/psycho
```

Edit `psycho/prototype/*.tsx` and save, and the window reloads. `DISCOBOX_PSYCHO_DIR` works in
place of the flag. Type-check with:

```sh
npx -p typescript@5.9.3 tsc -p psycho
```

- **"This build doesn't match your scripts":** your `psycho/model.ts` differs from the one the
  app was built with. Your TSX may use fields this build doesn't send. Build the app again for
  your commit.
- **New data, actions or host nodes:** these need Rust, as in Discobox Dev. Change
  `src/app/prototype.rs` and `src/ui/psycho/prototype.rs`, run `cargo test` to regenerate
  `model.ts`, then build again.
- **Words and layout:** `copy.ts` and the views are all TSX, so they need only the reload.

On Linux, or with Rust installed, `cargo run --features next-app` runs the same thing from
source, reloading `psycho/` from the checkout.
