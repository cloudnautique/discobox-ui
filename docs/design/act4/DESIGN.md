# Discobox shell: visual direction (Act 4) — design and handoff

14 Dec 2026 · Bill Maxwell · Live copy: https://claude.ai/artifact/VCmq9MxMhn7R8PVPF5Vh2i (comments and edits go there; this file is a snapshot)

## Summary

The new shell gets a visual finish and two behaviour changes, keeping its layout: Nav B, header B and the panel stay as specified in `docs/design/new-shell/DESIGN.md`.

- **Finish.** Depth replaces outlines, sentence-case type replaces tiny capitals, real icons replace letter tiles, and light and dark are designed as equals.
- **Brand.** One magenta→violet→gold gradient, used only for *needs you*.
- **Identity.** Each manager gets a hue that its workers share.
- **Home becomes a briefing.** One sentence on what happened, then the waiting request with its answer buttons.
- **Workers open on Activity.** A timeline of what the worker did, with the terminal one tab (⌘2) away.

The reference is Act 4 of the [storyboard canvas](https://claude.ai/artifact/MSXDddyj8kKKymuYayoczF), also in `boards/` in this package:

| Board | File | Shows |
| --- | --- | --- |
| 10 · Home opens on a briefing | `boards/png/Concept-home.png` | Home, light theme |
| 11 · A worker opens on what it did | `boards/png/Concept-worker.png` | Worker Activity tab, light theme |
| 12 · The same Home at night | `boards/png/Concept-home-dark.png` | Home, dark theme |
| 13 · The finish | `boards/png/Concept-kit.png` | Colour, type, lights, identity, icons |

The boards are HTML mock-ups, not renders from the app. Where this doc and a board disagree, this doc wins.

## Scope and non-goals

The palette, components, Home and the worker view change; navigation, routing, keys and the approval flow do not.

| Area | In scope | Stays as is |
| --- | --- | --- |
| Theme | New colour values, shadows, radii, type scale in `src/theme.rs`; disco gradient | Role names the TSX views already use |
| Sidebar | Icons, sentence-case section labels, manager avatars, harness usage card at the foot | Nav B structure and order (DESIGN.md decision 1) |
| Header | Avatar beside the name, tabs as a segmented control with icons | Header B layout, 52 px height |
| Home | Briefing heading and sentence, a single *needs you* card, manager card with activity bars | The three questions Home answers; feed and computers |
| Worker | New *Activity* tab, first in order | Terminal, Files and Services tabs; terminal rendering |
| Approvals | Inline Allow once / Deny on the needs-you card and Activity step | The approval sheet (`src/ui/approvals.rs`) and its rules |
| Panel | Restyled with the new tokens only | Tucked, floating and docked behaviour |

Non-goals:

- No new navigation or screens beyond the Activity tab.
- No change to how approvals are decided, only where the first answer can be given.
- Onboarding and Getting started get the new tokens only, not a redesign.

## Principles

Five rules decide every case this doc does not cover.

1. **Depth, not outlines.** Surfaces separate by fill and soft shadow. Hairlines (0.5 px) only between regions: sidebar edge, header bottom.
2. **One gradient, one meaning.** The disco gradient marks *needs you* and nothing else: the count badge, the needs-you card border, the waiting light. It is the only thing that glows.
3. **Tell, then show.** A screen leads with a sentence in plain words; counts and lists back it up.
4. **Whose work is whose.** A manager's hue appears on its avatar and, as a tint, on its workers' avatars, everywhere they appear.
5. **Light and dark are equals.** Each theme gets its own values; neither is the other inverted.

## Design tokens

The existing palette roles keep their names and get new values; four roles are added. Every text colour below passes 4.5:1 on the grounds it is used on (see Accessibility). Some values differ slightly from boards 10–13, which used pre-check colours. Machine-readable copy: `tokens.json`.

### Colour roles

| Role | Light | Dark | Used for |
| --- | --- | --- | --- |
| `canvas` | `#fbfaf8` | `#1c1b20` | Page background ("paper") |
| `chrome` | `#fbfaf8` | `#1c1b20` | Header; same as canvas, split by a hairline |
| `sidebar` | `#f1edf4` | `#1f1d23` | Sidebar (solid; see Renderer gaps) |
| `surface` | `#ffffff` | `#25242a` | Cards, raised controls |
| `border` | `#e8e5ea` | `#2c2b30` | Hairlines between regions only, 0.5 px |
| `selection` | `rgba(29,20,36,0.06)` | `rgba(255,255,255,0.07)` | Selected nav row, chips, inset panels, segmented track |
| `hover` | `rgba(29,20,36,0.04)` | `rgba(255,255,255,0.05)` | Row and button hover |
| `text` | `#1d1424` | `#f3eff7` | Primary text; primary button fill |
| `text-secondary` | `#5e4f6c` | `#b6aec1` | Secondary text, icons |
| `text-tertiary` | `#6b5c7a` | `#9a91a6` | Section labels, timestamps |
| `accent` | `#7a55b8` | `#c9b2f2` | Links, focus ring, sparkline bars, resource meter |
| `success` | `#177a45` | `#4ade80` | Running light, done steps, `+` diff counts |
| `warning` | `#c76a00` | `#ff9f0a` | Unchanged |
| `danger` | `#b4233a` | `#ff8a95` | Errors, `−` diff counts |
| `activity-attention` | `#b44fd6` | `#e08cff` | Solid stand-in for the disco gradient where a gradient cannot be drawn: lights and borders. The count badge's solid fill is `#cc6eea` light, `#e08cff` dark |
| `on-accent` | `#fbfaf8` | `#1c1b20` | Text on the primary button (primary button fill is `text`) |

New roles:

| Role | Light | Dark | Used for |
| --- | --- | --- | --- |
| `disco` | gradient 135°: `#f45cff` 0%, `#a77bff` 48%, `#ffc95c` 100% | same | Needs-you badge, card border, light |
| `disco-glow` | `0 10px 36px rgba(214,92,255,0.18)` | `0 10px 40px rgba(214,92,255,0.22)` | Shadow under needs-you surfaces only |
| `terminal-bg` | `#140b1c` | `#120a18` | Terminal and inline terminal excerpts |
| `terminal-fg` | `#efe6f6` | `#efe6f6` | Terminal text |

### Manager hues

A manager's hue is picked once at creation from this list (in order, wrapping) and stored with the manager. Workers use the tint. White initials pass 4.5:1 on every base colour.

| Hue | Base (avatar, initials in white) | Tint (worker avatars) |
| --- | --- | --- |
| Violet | `#6a46e0` | `#7a62b8` |
| Orchid | `#9b3fd6` | `#7a62b8` |
| Teal | `#2f7f74` | `#3f7d74` |
| Ember | `#b4541c` | `#9a5a34` |

The boards draw avatars as a conic gradient over the base; a flat base colour is the accepted fallback.

### Elevation, radius, type, spacing

| Token | Value |
| --- | --- |
| `shadow-card` light | `0 1px 2px rgba(40,20,60,0.05), 0 4px 16px rgba(40,20,60,0.05)` |
| `shadow-card` dark | `0 8px 24px rgba(0,0,0,0.28)` plus a 1 px top highlight `rgba(255,255,255,0.04)` |
| `radius-chip` / `control` / `row` | 7 / 8 / 8 px |
| `radius-card` / `radius-need` | 14 / 16 px |
| `radius-avatar` | 30% of its size (26 px → 8 px) |
| `display` | 30/36, weight 650, tracking −0.025em |
| `briefing` | 15.5/24, regular |
| `card-title` | 14.5/20, semibold |
| `body` | 13/18, regular; numbers tabular |
| `label` | 12/16, semibold, sentence case (replaces 10.5 caps) |
| `caption` | 11.5/15, regular |
| `mono` | 12/18, JetBrains Mono |
| Page padding | 30 top, 44 sides |
| Gaps | section 22, grid 20, card padding 18, rows 8 |

## Components

Each component below is specified in tokens; sizes are in points at 1×.

### Window and sidebar

- The macOS titlebar stays transparent with native traffic lights (`titlebar_inset` in `src/ui/mod.rs` already does this). The sidebar runs to the top edge under the lights; the header strip drags the window.
- Sidebar: 232 wide, `sidebar` fill, 0.5 px `border` on its right edge, 10 px side padding.
- Nav rows (Home, Needs you, Setup items): 30 tall, radius 8, 16 px icon in `text-secondary`, 13 medium label. Selected = `selection` fill. No outline on any row.
- *Needs you* count: a pill with the `disco` fill, 11 semibold digits in `#1d1424` in both themes, `disco-glow` at 35% strength. Hidden at zero.
- Section labels (*Managers*, *Boxes*): `label` style in `text-tertiary`, 16 px above, 6 below; the add button is a 14 px plus icon at the right.
- Manager row: 26 px avatar, name 13 medium, status line 11.5 `text-secondary`, both truncating.
- Worker row: indented 22, 7 px light, name 12.5 medium, elapsed time right-aligned and tabular.
- Foot: Harnesses, Credentials, Settings as nav rows; then a harness card (surface, `shadow-card`, radius 10) with the harness avatar, name, percentage of the 5-hour window and a 4 px meter.

### Header

- 52 tall, `chrome` fill, 0.5 px `border` below.
- Box or manager: 28 px avatar, name 13.5 semibold, role line 11.5 `text-secondary` (*worker of terraform-manager*).
- Tabs: a segmented control: `selection` track, radius 9, 3 px inset; the chosen segment is `surface` with `shadow-card`. Each tab has a 14 px icon and a 12.5 medium label.
- Status at the right: the light plus its words, 12.5 medium. Then the panel toggle icon.

### Status lights

| State | Drawing | Motion |
| --- | --- | --- |
| Stopped | 1.5 px ring, `text-tertiary` | None |
| Running | Solid `success` dot | None |
| Working | `success` dot with two halos (3 px at 12%, 6 px at 7%) | Halos fade between full and quarter brightness, 2.4 s a cycle at 12 fps (first built as a scale of 1→1.35, which redrew the window every frame); off when motion is reduced or the window is hidden |
| Needs you | `disco` dot, 10 px `disco-glow` | None; it should be still, so it reads as waiting |
| Done (timeline only) | 14 px check in `success` | None |

This replaces the spinning arc for *working*. Sizes: 7 in rows, 8 in cards, 9 in the kit.

### Avatars

- Manager: rounded square, radius 30% of size, manager hue, two-letter initials at 38% of size, bold, white. Sizes 20, 26, 28, 38, 40.
- Worker: the same shape in the manager's tint, initials from the worker's first two words (*Triage 4 new issues* → *T4*).
- Harness: the same shape in the harness's own colour (Claude Code `#b0532f`).
- Avatars are decorative: the name always sits beside them, so they are hidden from accessibility.

### Icons

One line set, 24-unit grid, 1.7 stroke, round caps and joins, drawn at 14, 15, 16 or 18. SVGs are in `icons/`. Needed, beyond the host node's current names:

| Name | Where |
| --- | --- |
| `home` | Sidebar Home |
| `inbox` | Sidebar Needs you |
| `sparkles` | Sidebar Harnesses |
| `gear` | Sidebar Settings |
| `search` | ⌘K field |
| `file` | Files tab |
| `services` | Services tab (four squares) |
| `issue` | Issue chips |
| `doc` | Report and file events |
| `clock` | Wake events |
| `computer` | Computers card (or reuse `monitor`) |
| `panel` | Panel toggle |
| `code` | Open in editor |

Already there and reused: `key`, `terminal`, `activity`, `branch`, `check`, `plus` (the package includes the concept's drawings of these for reference only). `disco-mark.svg` is the concept's small brand tile; the real mark stays `assets/brand/favicon.svg`.

### Buttons and chips

- Primary: `text` fill, `on-accent` label, 30 tall, radius 8, 13 medium, 13 px side padding. One per surface.
- Secondary: `surface` fill with a 0.5 px `border` ring and a 1 px shadow.
- Ghost: no fill, `text-secondary` label.
- Chip: 24 tall, radius 7, `selection` fill, 12 medium, optional 13 px icon. Branches and paths in `mono`. Diff counts as `+214` in `success`, `−38` in `danger`, then `· 6 files` in `text-secondary`.

### Cards

- `surface` fill, radius 14, `shadow-card`, padding 18; no border.
- Inset blocks inside a card (a report quote) use `selection` fill, radius 10, padding 10/12.

### Needs-you card

- A card with a 1.5 px `disco` border, radius 16, and `disco-glow`. Padding 16/18.
- Left: the asking worker's 36 px avatar. Middle: title 14.5 semibold, one detail line 13 `text-secondary`, then chips (branch, diff). Right: Deny (ghost), Review (secondary), Allow once (primary).
- Review opens the existing approval sheet. Allow once and Deny answer directly and show the result in place for 2 s before the card leaves.
- With more than one request: show the newest card in full, then a row *2 more need you* that opens the Needs you list.

### Top bar search (⌘K)

- A 280 wide, 30 tall field in the Home header, `selection` fill, radius 8, placeholder *Search, or ask terraform-manager*, ⌘K hint at right.
- Scope for this release: it opens the existing command or search surface, if there is one. Asking a manager from here is an open question below.

## Screens

Two screens change shape: Home (boards 10 and 12) and the worker's new Activity tab (board 11). Every other screen takes the new tokens and components with no layout change.

### Home

One column, top to bottom. The page scrolls; nothing is pinned.

1. **Date**: `label` weight at 13, `text-secondary` (*Monday, 14 December*), in the user's locale.
2. **Greeting**: `display`. *Good morning.* before 12:00, *Good afternoon.* before 18:00, *Good evening.* after.
3. **Briefing**: `briefing` style, at most 640 wide, at most two sentences. The key facts are in `text`, the rest in `text-secondary`.
4. **Needs-you card**: shown only when something needs you.
5. **Two columns**, 1.25 : 1, gap 20. Left: *Your managers*, one card each. Right: *Since yesterday* (the feed card) and one card per computer.

Manager card, top to bottom:

- Avatar 38, name, status line; at the right, 24 hourly activity bars (140×28, `accent`, opacity 35–100% by value) over *last 24 h*.
- The newest report as an inset block: title semibold, first paragraph as a quote.
- Workers: light, name, and either the state (*waiting on you*) or the next wake (*Mon · 09:00*).

Feed rows: a 28 px icon tile in `selection`, text 13, time right in `text-secondary`. New rows (since Home was last looked at) have their key words in semibold.

States:

| State (`HomeModel.state`) | What shows |
| --- | --- |
| `loading` | Greeting and date; briefing and cards as `selection` blocks at their final sizes, no shimmer |
| `firstRun` | Greeting, then *Let's set up your first manager.* and the existing first-run content |
| `noHarness` | Briefing says a harness needs setting up; the needs-you card becomes a plain card with *Harnesses* |
| `unreadable` | The existing message, in a plain card |
| `ready`, nothing needs you | Briefing ends *Nothing needs you.*; no card; the needs-you light in the sidebar is hidden |
| `ready`, several requests | Newest request as the card, then a row *N more need you* |
| Nothing happened since last visit | Briefing: *All quiet since yesterday.*; feed shows the last 4 events in `text-secondary` |

Width: below 900 wide the two columns stack, managers first. Above 1500 the content stops at 1500 (`home-max-width`) and centres.

### Worker Activity tab

Activity becomes the first tab for workers: *Activity, Terminal, Files, Services*. A new worker opens on Activity. Managers keep Terminal first (decision 2 in DESIGN.md is about managers). Ordinary boxes are an open question.

Layout: a timeline column (flexible) and a 280 px rail, gap 28, padding 26 top, 32/36 sides.

Timeline, newest first, under the label *What it did*:

- Each step: a 22 px marker (done: check on `success` at 12%; waiting: `disco` with a white centre and glow), title 13.5 medium, time right, then optional detail.
- Steps join with a 1 px `border` line from marker to marker.
- Detail types: chips (branch, diff, file, issue numbers); an inline approval (the request text, then Allow once, Allow for this box, Deny); a terminal excerpt (`terminal-bg`, radius 10, up to 4 lines of mono 12, commands dimmed to 55%).
- The current step, while working, shows the *working* light and the last terminal line, updated live.
- More than 20 steps: the oldest collapse into *Show 14 earlier steps*.

Rail cards:

- *Asked to*: the instruction the manager gave, quoted, with the manager's avatar, name and time.
- *This box*: running time, memory, harness, repository, as key–value rows.
- An *Open the terminal ⌘2* button.

Empty Activity (a box that has not done anything yet): *Nothing yet. Steps show here as it works.* and the rail as usual.

## Copy

UI copy follows `docs/UX-SPEC.md` verbatim, so these strings land in the spec (and DESIGN.md for the new shell) before or in the same PR as the code. Placeholders are in braces.

New strings:

| Where | String |
| --- | --- |
| Home greeting | *Good morning.* / *Good afternoon.* / *Good evening.* |
| Home briefing, something done | *{manager} {what it did}. One thing is waiting on you.* (*{N} things are waiting on you.*) |
| Home briefing, nothing waiting | *{manager} {what it did}. Nothing needs you.* |
| Home briefing, quiet | *All quiet since yesterday.* |
| Home briefing, first run | *Let's set up your first manager.* |
| Needs-you card title | *{worker} wants to {action}* (from the request kind, e.g. *push a branch*) |
| Needs-you card detail | *to {target} with your {credential} · asked {when} by a worker of {manager}* |
| Needs-you overflow | *{N} more need you* |
| Home section | *Your managers*, *Since yesterday* |
| Manager card | *last 24 h*, *waiting on you* |
| Worker tab | *Activity* |
| Activity label | *What it did* |
| Activity overflow | *Show {N} earlier steps* |
| Activity empty | *Nothing yet. Steps show here as it works.* |
| Rail cards | *Asked to*, *This box*, *Open the terminal* |
| Header status | *Waiting on you* |
| Search field | *Search, or ask {manager}* |

Changed strings:

| Where | Was | Becomes |
| --- | --- | --- |
| Sidebar and panel section labels | All caps (*MANAGERS*) | Sentence case (*Managers*) |
| Home feed heading | *Since you were here* | *Since yesterday* when the last visit was yesterday; otherwise unchanged |

The briefing sentence is the hard one. For this release it is assembled from the same facts the feed already has (counts of finished workers, reports written, requests waiting), using fixed templates. A manager-written summary is an open question.

## Data and model needs

Home needs four small additions to models that exist; the Activity tab needs a new model and a source of steps that does not exist yet. Model names are from `psycho/model.ts` on `proto/new-shell`.

| Need | Today | Change | Where |
| --- | --- | --- | --- |
| Briefing sentence | Not modelled | `HomeModel.briefing: { lead: string, strong: string[] }`, built in Rust from feed facts and templates | `src/ui/psycho/home.rs` |
| Greeting and date | Not modelled | `HomeModel.greeting`, `HomeModel.date`, from the local clock | same |
| Request preview on the card | `HomeNeed { text, detail, button, go }` | Add `who` (worker key and name), `action`, `target`, `chips` (branch, `+`/`−` counts, file count) when the request carries them | `HomeNeed`; request payload from the server |
| Inline answer | Review opens the sheet | `Action` variants for Allow once and Deny on a request id, using the same job the sheet uses | `src/app.rs`, `Jobs` |
| Manager activity bars | Not modelled | `HomeManager.activity: number[24]`, events per hour, 0–1 normalised | `HomeManager` |
| Manager hue | Not modelled | `hue` stored with the manager (pref or box tag), exposed on `HomeManager`, `ManagerRow`, `WorkerRow`, `TreeBox` | `src/prefs.rs` or server tag |
| Worker initials | Not modelled | Derived in Rust, exposed with the hue | same models |
| Activity steps | Not modelled; `ActivityLine { when, text }` exists for the panel | `ActivityModel { steps: Step[], asked?: Quote, box: KeyValues }`, `Step { kind, title, when, state, chips?, excerpt?, request? }` | New `src/ui/psycho/activity.rs` |
| *Asked to* quote | Not modelled | The instruction the manager sent when it started the worker | Server: manager → worker launch record |

The source of Activity steps is the open engineering question. Options, cheapest first:

1. **Derive from what the app already sees.** Requests, git branch and diff stats, files written, wake and finish events. Gives about half of board 11 (no "reproduced #409" steps).
2. **Read the harness transcript.** Claude Code writes a structured session log; parse tool calls into steps. Gives all of board 11, per harness.
3. **A server-side step feed.** Discobox records steps for every harness in one shape. Most work; best long-term.

The proposal is to ship option 1 behind the Activity tab, and decide between 2 and 3 separately.

All server calls stay on worker threads through `Jobs`, with results applied in `State::apply` and stale generations dropped, as in CLAUDE.md.

## Renderer gaps

Most of what the boards need is in `@rune/ui`; `psycho/rune.d.ts` now declares it. What is left is Rust-only. Checked against Rune `7cf13214` (our pin since 2026-12-15) and `b9a17fb5` (the pin before; the props below existed there too).

| Gap | What there is | What ships | Still missing |
| --- | --- | --- | --- |
| Gradient fill | `gradient={[colour, …]}` (2 to 16 stops, **spaced evenly**) with `angle` (CSS degrees) or `radial`, painted over `fill` | The disco gradient on the count badge and the needs-you light, with stops `#f45cff`, `#a77bff`, `#ffc95c` (the doc's 0, 48 and 100% become 0, 50 and 100%) | A gradient **border** (the needs-you card's): `activity-attention` solid stays. Rust has conic gradients driven by `Live` bindings, not exposed to TSX |
| Shadows | `shadow` takes an elevation name (`card`, `control`, `badge-glow`, `disco-glow`), mapped by `Palette::shadow`. `El::drop_shadow` (Rust-only) casts from the element's rendered alpha instead of its rounded box | All four names in use. **`drop_shadow` was tried on the waiting dot's glow (the one Rust-drawn glow) and renders the same; it is not adopted.** Every shadowed surface here is a rounded box, where the two shadows coincide, so it would only add a host node. It is worth reaching for when something non-rectangular should glow (an icon glyph, a cut-out avatar) | None for now |
| Sidebar translucency | `El::backdrop_blur(sigma)` (Rust) blurs what Rune has already drawn *behind the element in the same window*; `El::system_material` is the behind-window kind (macOS, Linux Wayland, opt-in Windows 11) | Solid `sidebar` | **Not shipped.** `backdrop_blur` has nothing to blur: the sidebar sits on the window background, with no content behind it, so it would draw a tinted flat colour at a GPU cost. The translucent look in the design is the system vibrancy, i.e. `system_material`, which a snapshot cannot show and Linux X11 does not draw; it needs trying on macOS (and a look at contrast over a busy desktop) before it is turned on. Neither is in PsychoScript |
| Mixed-weight text in one paragraph | `<rich>` (`rich([...])`): runs with `weight`, `color`, `italic`, `mono`, `size`, `underline`, `strike`, `href` | The Home briefing is one `<rich>` paragraph | None |
| Letter-spacing | `tracking` on text, in points | The Home greeting at `-0.025em` (`-0.75` at 30 pt) | None |
| Pointer drag | `onDrag` (`phase`, `x`, `y`, `fx`, `fy`, `dx`, `dy`, `cancelled`) and `dragAxis` | The panel grip and the usage resize handle stay Rust host nodes (`panelGrip`, `usageResize`): the grip also nudges with the arrow keys, and PsychoScript has no key-handler prop. **The box header moves the window on macOS** (`El::window_drag_only` on the header, from `src/ui/workspace.rs`): a press on its bare parts drags, a double press does not zoom, and its tabs, pills and buttons keep their presses (unit-tested; the strip above it keeps `window_drag`, whose double press zooms, as a titlebar should) | Key handlers are Rust only; `window_drag_only` is not a PsychoScript prop (the header is wrapped in Rust) |
| Breathing halo | Only `statusLight` animates (`animate`) | Extend the `statusLight` host node in Rust with the new *working* drawing | Done in Rust anyway |

Icons are a host node with a fixed list (`IconName`). The twelve new icons in Components go into `src/ui/psycho/mod.rs` `icon` and the `IconName` type together; `cargo test rune_types_match_the_engine` holds the two in step.

## Implementation plan

Seven PRs land the direction. PRs 1–3 are finish only and change no behaviour; 4–7 add behaviour and wait for their copy to be signed off. Each PR follows CLAUDE.md: one coherent slice, a commit message saying what a user can now do, and `cargo fmt`, `clippy -D warnings`, `cargo test` and `tsc -p psycho` green.

1. **Tokens.** New values in `src/theme.rs` for both themes; add `terminal-bg`, `terminal-fg`, and the `disco` stand-in through `activity-attention`. Confirm the `shadow` format with one card. Update the `--snap` scenes' PNGs.
    - Gate: every `shell-*` snap reviewed against boards 10–13; `parity_*` baselines re-recorded in this PR, with before/after PNGs in its description.
2. **Icons and lights.** The twelve icons in the `icon` host node and `IconName`; the new *working*, *needs you* and *stopped* drawings in `statusLight`, with the reduced-motion check.
    - Gate: a snap scene showing every light and icon in both themes.
3. **Sidebar, header and controls.** Sentence-case labels, nav rows with icons, the count badge, avatars with initials, the harness card at the foot, segmented tabs with icons, button and chip styles in `shell/kit.tsx`.
    - Needs a stored manager hue (model change, `src/prefs.rs` or a server tag).
    - Gate: `scene_*` accessibility tests unchanged except for label text.
4. **Home briefing.** Greeting, date, briefing templates and the new Home layout in `shell/home.tsx`, with the states table.
    - Unit tests in `app.rs` for briefing assembly from a demo `State`: nothing waiting, several waiting, quiet, first run.
    - Snap scenes: `shell-home` (ready), `shell-home-quiet`, `shell-home-many`, each light and dark.
5. **Needs-you card with inline answers.** `HomeNeed` preview fields, Allow once and Deny actions through `Jobs`, the 2 s result, the overflow row.
    - Tested only with `--demo` or a headless scene: approvals change a box (CLAUDE.md).
6. **Manager activity bars.** `HomeManager.activity` from the feed's events; the bar chart in the manager card.
7. **Worker Activity tab, option 1.** `ActivityModel`, `activity.rs`, the tab first for workers, timeline and rail, inline approval, empty state.
    - Snap scenes `shell-worker-activity` and `shell-worker-activity-empty`.

PRs 2 and 3 can run in parallel after 1. PRs 4 and 6 need 3. PR 5 needs 4. PR 7 needs 2 and 3.

Track each PR as a row in `docs/PARITY.md` when it moves, as the repo already does.

## Accessibility

With the token values in this doc, every text pairing passes WCAG AA (4.5:1). Two rules keep it that way: never put `text-tertiary` on `selection` in dark mode (4.16:1), and never put white text on the disco gradient (2.68:1 at its magenta end).

Contrast of the values that changed or were at risk, computed from the hex values (transparent roles composited onto their ground):

| Pairing | Light | Dark |
| --- | --- | --- |
| `text-tertiary` on `sidebar` | 5.28 | 5.54 |
| `text-tertiary` on `canvas` | 5.86 | 5.68 |
| `text-secondary` on `sidebar` | 6.46 | 7.80 |
| `accent` on `sidebar` | 4.76 | 8.85 |
| `success` text on `surface` | 5.38 | 8.83 |
| `danger` text on `surface` | 6.48 | 6.83 |
| Primary button label | 17.09 | 15.08 |
| Badge digits (`#1d1424`) on the gradient, lightest–darkest stop | 5.88–11.68 | same |
| White initials on manager hues | 4.76–5.89 | same |

This closes the two gaps the current design system flags: `text-tertiary` failed on every ground (2.85–3.79), and the light accent on the sidebar was 4.36.

Other requirements:

- **Motion.** The breathing halo and the 2 s answer confirmation respect reduced motion: no halo animation, and the confirmation shows without a fade.
- **Colour is never alone.** Every light has words beside it (*Waiting on you*, *Running*), and diff counts keep their `+` and `−` signs.
- **Avatars** are hidden from assistive tech; the name beside them is the label.
- **Inline answers.** Allow once and Deny on the card are real buttons with the request in their accessible name (*Allow once: push triage/w50-labels*). The card is a `region` labelled by its title.
- **Activity timeline** is a list; each step is a list item whose label is its title and time; the waiting step is announced as *needs you*.
- **Focus ring**: 2 px `accent` outside the control, radius +2.

## Open questions

- [ ] Where does a manager's hue live: a local preference (per machine) or a server tag (same on every machine)? A tag is better if people use more than one machine.
- [ ] Which source of Activity steps comes after option 1: the harness transcript or a server-side step feed?
- [ ] Does Activity come first for ordinary boxes too, or only for workers?
- [ ] Should the briefing ever be written by the manager itself, instead of templates?
- [ ] What does ⌘K do in this release: search boxes only, or also send a message to the selected manager?
- [ ] Is inline Allow once on Home acceptable for every request kind, or should some kinds always open the sheet (credentials that reach production, for example)?
- [ ] Does Rune's `shadow` prop render today, and in what format?
- [ ] Is a gradient `Color` or a `disco` host node the right way to add the gradient to Rune?
