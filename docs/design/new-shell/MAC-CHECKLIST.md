# First run on a Mac: a ten-minute checklist

For trying a downloaded, **unsigned** CI build of the new shell. Nothing here is required to
finish: stop at the first thing that looks wrong and send back what is under "If something
fails". Each step says what you should see.

**Changes real boxes or your real server:** only the steps marked ⚠. Everything else only reads.
Don't click ⚠ actions unless you mean to; this checklist never asks you to.

## 1. Open it (1 min)

1. Unzip, and move `Discobox.app` where you like.
2. macOS blocks unsigned downloads. Run once:
   `xattr -dr com.apple.quarantine Discobox.app`
   (or right-click › Open › Open). You should see no "damaged" or "unidentified developer" wall
   after this.
3. Open it. The first window is the **managers shell** (the default). The classic window is the
   escape hatch: **View › Classic View** in the menu bar (kept from then on), or a single run
   with `open -a Discobox --args --classic`. View › New Shell goes back. A preferences file
   saved by an older version, which says `classic` without anyone having chosen it, also opens
   the managers shell once.

**Which key it should reuse.** If you used the Swift Discobox app, the new app reads the same
Keychain item (service `ai.discobox.desktop.iroh`, account `client-identity-v1`), so it is the
same computer to your servers and needs no new enrollment. macOS may ask once to let Discobox
use that Keychain item: allow it. With an empty Keychain it imports the CLI key
(`~/.discobox/…/iroh/id_ed25519`) if there is one, and only then makes a new key (that new key
would need enrolling on each server).

## 2. Connection (1 min)

1. **Settings › Connections.** You should see **This computer** (or your named computers) with
   **Connected**. A local server is reached over its socket; a remote one over iroh or HTTPS.
2. **Add Connection › Test Connection** with an address you trust. It only reads the default
   project. A good address says it verified; a bad one prints
   `Step that failed / Route tried / Error`. Cancel out: **don't Save** unless you want it. ⚠ Save
   adds a connection.
3. **Settings › Diagnostics.** Each computer lists its status and route. **Copy Diagnostics**
   puts the text on your clipboard.

## 3. Each Settings tab (2 min)

- **Appearance, Notifications, Keybindings:** open each. Changes apply at once and are local to
  this app. (⚠ *Test Notification* sends a macOS notification; harmless.)
- **Diagnostics:** as above, plus the refresh switches.
- **Harnesses, Credentials:** list what your server has. If your sign-in isn't allowed to read
  them you should see "This sign-in isn't allowed to read that here.", not an empty page.
  ⚠ *Make default*, *Rotate token…*, and *Review* change your real server.

## 4. The new shell (3 min)

- **Sidebar:** Discobox and your computer's name at the top (never an internal host name), Home,
  *Needs you*, *Managers* with their workers, *Boxes*, and Harnesses / Credentials / Settings at
  the bottom. The box this app runs in, if any, says "This box". *Needs you* says "Couldn't
  read requests." if the server won't list them, never a false "Nothing needs you."
- **Home:** your managers and what they are doing. Reading is safe; ⚠ *Start onboarding*,
  *New box* and the **+** by Managers create things.
- **A manager:** open one. Tabs: Terminal, Files, Overview, Reports, Jobs. Overview, Reports
  and Jobs only read. If this sign-in doesn't lead the manager, you should see a calm message
  that says so, not a blank page. ⚠ *Run the check*, *Approve* and *Deny* act on real state.
- **A running box:** Terminal opens on a running box. ⚠ Opening a terminal **attaches**, which
  keeps a running box awake and **starts a stopped one**: open only boxes you are happy to wake.
  Prefer **Files** and **Details** for a first look.
- **A stopped box:** clicking it only reads: its saved screen, read-only, and **Start** is the only
  thing that starts it. Click one stopped box and watch it for a minute in the sidebar. **If it
  starts or wakes, tell us which box and what it showed**: that is a bug (the app sends no start or
  attach on a click, so a read it makes is waking it).
- **The panel:** the pill bar at the top right of a box (tucked), then click it (or use the shortcut
  printed on it) to float it; **Dock** to dock it; the corner buttons move it. It shows what needs you,
  services and ports, and usage. Its **Usage** link opens Harnesses › Usage.
- **Harnesses and Usage** (sidebar bottom): each harness, how it signs in, and quota readings.
  ⚠ Sign-in, *Make default* and *Repair* change real state.

## 5. Sleep and wake (1 min)

Close the lid for ~30 seconds, open it. Within a few seconds the app should reconnect on its
own: the banner says "Reconnecting…" then disappears, and your boxes stay on screen meanwhile.
A terminal you had open should say reconnecting, then come back.

## 6. Leave it running for a few minutes

It should be quiet: no spinning beachball, no growing memory, no repeated error banners.
The app reads your server every 15 s (3 s only while its event stream is down), harnesses and
usage every 20–30 s, and waits five minutes before asking again about anything the server
refused.

## If something fails

Send back, in one message:

1. **Settings › Diagnostics › Copy Diagnostics**, pasted. It names the step that failed (key
   store, route, enrollment or the server refusing), the route tried and the error. It holds no
   keys or tokens.
2. The macOS version and chip (Apple menu › About This Mac).
3. A screenshot of the window, and what you clicked just before.
4. If the app crashed: the report from Console.app › Crash Reports, named `Discobox`.
