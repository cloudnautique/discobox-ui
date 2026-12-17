Discobox Dev
============

A developer build of the Discobox app that loads its TSX views from a folder on
disk and reloads them when you save. It is a separate app (its own name and
bundle id) and never replaces Discobox. It doesn't open discobox:// links.

Open it
-------
This build is not signed with a Developer ID or notarized, so macOS refuses the
first launch of a downloaded copy. Either:

  xattr -dr com.apple.quarantine "Discobox Dev.app"

or Control-click the app, choose Open, then Open again (on recent macOS: try to
open it once, then System Settings › Privacy & Security › Open Anyway).

Run it against your checkout
----------------------------
  "Discobox Dev.app/Contents/MacOS/discobox" --psycho-dir ~/src/discobox-ui/psycho

Add --demo to work against built-in sample data instead of a server.

Edit psycho/**/*.tsx and save; the window updates. Type-check with Node only:

  npx -p typescript@5.9.3 tsc -p psycho

If the window says the build doesn't match your scripts, your checkout's
psycho/model.ts or psycho/model/ differs from the one this build was made from:
build Discobox Dev for your commit. Full instructions: docs/PSYCHOSCRIPT.md, "Discobox Dev".
