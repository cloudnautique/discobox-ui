Discobox UI Next
================

The onboarding and managers prototype as an app of its own. It runs beside
Discobox and never replaces it:

- its own name and bundle id (ai.discobox.Rune.next)
- its own settings folder:
  ~/Library/Application Support/discobox-ui-next
- its own keychain entry
- it doesn't open discobox:// links

What is real and what is fake
-----------------------------
By default everything is sample data, and nothing reaches a server. That covers
the computer, the boxes, managers, approvals, credentials and the "Set it up
with Claude" conversation.

  --live  Opens the classic Boxes window on a real server, chosen as the CLI
          does: --server, $DISCOBOX_SERVER, Next's own servers.json, then this
          Mac's local Discobox. That is real, and acts on real boxes.
          Onboarding is off in this mode.

Open it
-------
This build is not signed with a Developer ID or notarized, so macOS refuses the
first launch of a downloaded copy. Either:

  xattr -dr com.apple.quarantine "Discobox UI Next.app"

or Control-click the app, choose Open, then Open again. On recent macOS, try to
open it once, then System Settings › Privacy & Security › Open Anyway.

Double-clicking runs the scripts built into the app, on sample data.

Iterate on the TSX
------------------
With a checkout of the branch it was built from:

  "Discobox UI Next.app/Contents/MacOS/discobox" --psycho-dir ~/src/discobox-ui/psycho

Edit psycho/**/*.tsx and save; the window updates. Type-check with Node only:

  npx -p typescript@5.9.3 tsc -p psycho

If the window says the build doesn't match your scripts, your checkout's
psycho/model.ts differs from the one this build was made from. Build the app
again for your commit.

Full instructions: docs/design/onboarding/NEXT.md
