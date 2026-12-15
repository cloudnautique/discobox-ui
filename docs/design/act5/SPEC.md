# Act 5: usage card, agent icons, and Home under load

Builds on [Act 4](https://github.com/cloudnautique/discobox-ui/blob/main/docs/design/act4/DESIGN.md), which merged in #92. Boards 14–17 are in the last row of the
[storyboard canvas](https://claude.ai/artifact/MSXDddyj8kKKymuYayoczF). Where this file and Act 4
disagree, this file wins. Colours are in [tokens.json](tokens.json).

| Part | Today | After |
| --- | --- | --- |
| Sidebar usage card | One agent: the first reading with a 5-hour window | Every agent you are running, closest to its limit first |
| Agent icons | Initials on the Claude Code colour for every agent; plain letter tiles elsewhere | A glyph and colour per agent |
| Home feed | Every state change, up to 50 rows | One row per box, with its outcome; 6 rows, then *Show N more* |
| Home columns | The last card in each column stretches to fill | Cards end where their content ends |
| Wide windows | Cards get wider | Managers go two across |

## 1. Usage card (board 14)

### Which agents are in it

1. Take the harness configs on every connected computer in scope that have a reading with at
   least one window.
2. Keep a config if a box that runs it is running (`Sandbox::is_running`), or if it is **close**
   (below). A close agent shows even when idle, so you know before you start a box on it.
3. If that leaves none, show the default harness's reading. If it has none, there is no card.
4. Merge configs with the same agent and the same name across computers into one row, using the
   reading with the highest **pressure**.

There is no ticker, no rotation, and the card does not follow the selected box. The pill bar
already shows the open box's agent.

### Which number a row shows

| Window | Limit | Close at |
| --- | --- | --- |
| 5-hour | 75% | 75% and over |
| Weekly | 90% | 90% and over |
| Any other | 90% | 90% and over |

These are the limits `verdict` in `src/ui/psycho/harnesses.rs` uses today, so the card and the
Usage tab always agree. *Pressure* is `used / limit`. A row shows its window with the highest
pressure; on a tie, the 5-hour one. A plan with no 5-hour window therefore still gets a row (today
it never shows).

A window whose reset time has passed has no pressure and is never close. If all of an agent's
windows are like that, the row reads *—* with *Awaiting update* under an empty meter.

### Order and count

- Highest pressure first. Re-sort only when the set of agents changes or one crosses its limit, so
  rows don't swap as numbers tick. An *Awaiting update* row keeps the place it had.
- The card never has more than three lines:

| Agents | What shows |
| --- | --- |
| 1 to 3 | A row each |
| 4 or more | The two with the highest pressure, then the **rest line** |

A third agent gets its row because the rest line would save only about 10 px. The rest line says
whether opening Usage is worth it: *2 more, all fine*, or *2 more, 1 close to its limit* (*2 close to
their limits*). A hidden agent that is awaiting an update counts as fine.

### Drawing

| Part | Value |
| --- | --- |
| Card | As merged: `surface`, `shadow="card"`, radius 10, padding 10; 11 between rows |
| Glyph | Agent avatar, 22 |
| Name | 12 medium, `text`, truncates first |
| Value | 12, tabular, right: *38%* in `text-secondary`, then *5h* or *week* |
| Meter | 4 high, radius 2, `selection` track, `accent` fill, 2% minimum |
| Close | Value semibold in `text`, meter `warning`, and a line under it: *resets in 40 min*, 11.5 `text-secondary` |
| Rest line | 0.5 px `border` above it, then 9 px. Up to 3 of the hidden agents' glyphs at 16, overlapping by 5; the words at 11.5 `text-secondary`, or semibold `text` when one is close; a 10 px `chevron-right` |

`warning` is used for the meter only. On white it is 3.8:1: enough for a graphic, not for text.

### Behaviour

- The card is one button, rest line included, with the `hover` fill and a pointer. It opens Harnesses › Usage (`harnessesTab`, `usage`).
- Help on hover: every window and its reset for each agent, for example *Codex: 81% of its 5-hour
  window, resets in 40 min. 24% of its week, resets Thu 09:00.*
- Accessible name: the same text, prefixed *Usage.*
- Nothing animates. A refused or delayed read keeps the last rows.

### Model

`harness_card` in `src/ui/psycho/shell.rs` becomes `usage`, and `FootCard` becomes:

```ts
type UsageCard = { rows: UsageCardRow[]; rest?: UsageRest; label: string };
type UsageRest = { agents: AgentKind[]; text: string; close: boolean };  // 4 or more agents
type UsageCardRow = {
  agent: AgentKind;
  name: string;
  percent: string;   // "81%", or "—"
  window: string;    // "5h", "week", or empty
  used: number;      // 0 to 1
  close: boolean;
  note?: string;     // "resets in 40 min", "Awaiting update"
};
```

All of this comes from readings the app already polls; there is no new request.

## 2. Agent icons (board 14)

| `AgentKind` | Colour | White on it | File |
| --- | --- | --- | --- |
| `claude` | `#b0532f` | 5.1 | `icons/agent-claude.svg` |
| `codex` | `#2f62c9` | 5.7 | `icons/agent-codex.svg` |
| `opencode` | `#57505f` | 7.7 | `icons/agent-opencode.svg` |
| `copilot` | `#a63d6f` | 6.0 | `icons/agent-copilot.svg` |
| `gemini` | `#0f7796` | 5.1 | `icons/agent-gemini.svg` |
| `other` | `selection` | initials in `text-secondary` | none |

- White glyph at 64% of the tile, 24 grid, 2.2 stroke (heavier than the 1.7 line set, because it is
  drawn at 10 to 18 px). Tile radius is 30% of its size. Same colours in light and dark.
- The glyphs are original drawings, not the vendors' logos. Using an official mark instead is a
  brand-guideline decision; it would replace the SVG and nothing else.
- Sizes: 16 in the rest line, 18 in the box header and panel, 22 in the usage card, 28 on Harnesses, Usage and setup.
- They replace `<Avatar harness>` in `sidebar.tsx` and the letter `<Tile>`s in
  `harnesses.tsx` and `onboarding/harness.tsx`. `Tile dark` marks the default harness and a close
  limit today; with a coloured tile, the words already beside it (*Default*, the verdict) carry
  that. Check that both are on screen before removing it.
- Decorative: the name is always beside them.

**How the kind is decided.** In Rust, from the harness config: its id, then its name, lowercased,
matched on whole words (*claude*, *codex*, *opencode*, *copilot*, *gemini*). *Codex (team)* is
`codex`. Don't use the reading's `provider`: OpenCode with a ChatGPT sign-in reports `codex`.

## 3. Home under load (boards 15–17)

### What goes wrong today

- The feed has a row per transition. One box that restarts adds *stopping*, *stopped*, *starting*,
  *idle*, *working*. Fifty rows is an hour or two of a busy day.
- *Your computers* sits under the feed, so it is pushed off screen.
- `fill` stretches the last manager card to match the feed's height, leaving a large empty card.
- Box names arrive with live status in them (*…: 3 monitors still running*, *…: Running cd /work…*,
  a leading spinner character), so one box reads as several and rows truncate before the useful part.

### Rule 1: cards end where their content ends

Remove `fill` from `ManagerCard`, the `grow` on the last computer card, and `align="stretch"` on
`home-columns` (use `start`). The shorter column simply ends.

### Rule 2: the feed is outcomes, one row per box

Keep recording every change as now: the 24-hour bars and the briefing use them. Fold only when
building `HomeModel.feed`:

1. Group entries by host and box id, not by text. Reports group by manager.
2. Each group becomes one row with the first outcome that applies, dated by that entry:

| Outcome | When | Row | Icon |
| --- | --- | --- | --- |
| Failed | Latest state is *failed* | **name** failed | `alert` |
| Waiting | Latest state is *waiting* | **name** is waiting for you | `bell` |
| Working | Latest state is *working* | **name** is working | `activity` |
| Finished | It went to *done* at any point | **name** finished | `check` |
| Report | A manager's report changed | manager wrote **title** | `doc` |
| Deleted | Deleted, with none of the above | **name** deleted | `x` |
| Nothing to report | Only created, starting, stopping, stopped, idle or archived | Rolled up | `services` |

3. A second line, 12 `text-secondary`, when there is something to add: *by Codex*, *by Codex, then
   archived*, *and 1 earlier report*.
4. Everything with nothing to report becomes one last row, *N other boxes started or stopped*,
   dated by its newest entry, in `text` at normal weight.
5. Newest first. Show **6** rows (**3** in one column), then *Show N more*, which expands in
   place until Home is left. Reserve the last shown row for the roll-up when there is one. No
   scrolling area inside the card.
6. A new row's icon is `accent`, a seen one's is `text-secondary`. This replaces the dot and the
   all-bold text: only the name or title is semibold.
7. A row opens its box, or the manager's Reports for a report. Rows for boxes that are gone, and
   the roll-up, aren't buttons.

`FEED_LIMIT` counts raw entries. Raise it from 50 to 500, because one box can now use many entries
for one row; the 24-hour bars and the briefing's counts become accurate too.

### Rule 3: names are names

Use a display name everywhere on Home and in the sidebar:

- Strip leading Braille characters (U+2800–U+28FF) and the spaces after them.
- Show live status separately: 12 `text-secondary` after a worker's name (*Running tests*), or in
  a manager's status line (*Running · 3 workers working*).

The status should come from the server as its own field, beside a stable `displayName`. Until then,
split only at endings we know the server writes: `: Running …`, `: Writing …`, `: Reading …`,
`: answer: …` and `: N monitor(s) still running`. Never split at other colons: *Review PR #93:
new-shell follow-ups* is a name. Renaming a box must still show and save the full stored name.

### Rule 4: managers scale from cards to lines

- Up to 3 managers: a card each.
- 4 or more: a card for each manager that needs you, is working, has a worker that is, or wrote a
  report since your last visit. The rest are 44 px lines in one card: avatar 26, name, status,
  *Last report 2 days ago*. If all are quiet, all are lines.
- Order: needs you, then working, then the rest, by name inside each. Decide order and card-or-line
  when Home opens, and change it during a visit only when a manager starts to need you.
- Workers in a card: 4, ordered waiting, failed, working, done, stopped; then *N more workers*,
  which opens the manager.
- No report: no *No reports yet* line in a card. Keep it in the quiet line.

### Rule 5: computers are rows

One card, one row per computer: `computer` icon, name, then *6 running · 5 stopped · 39.9 GiB*. The
row opens Pool resources and has a chevron. When stopped boxes hold a lot, the line reads
*4 stopped · 2 of them hold 10.9 GiB* with *Review*. Omit a zero count. Above 4 computers, show 4
(those with *Review* first), then *N more*.

### Rule 6: widths

Width is Home's own, beside the sidebar.

| Width | Layout |
| --- | --- |
| Under 860 | One column: needs you, managers, feed (3 rows), computers. Side padding 28 |
| 860 to 1279 | Two columns, 1.25 : 1, gap 20 |
| 1280 and over | Right column fixed at 400, gap 24. Manager cards two across, gap 14, tops aligned; quiet lines span both. With one manager card, it stays one across at up to 720 |

Content still stops at 1500 and centres. `HomeModel.wide: boolean` becomes
`columns: "one" | "two" | "wide"`.

### Model

```ts
type HomeFeedRow = {
  icon: IconName;
  lead?: string;    // "web-manager wrote "
  strong?: string;  // the name or title
  rest?: string;    // " finished"
  sub?: string;
  when: string;
  new: boolean;
  go?: HomeGo;      // absent when there is nothing to open
};
// HomeModel: feed holds every folded row; feedShown is 6 or 3; feedOpen is true after Show N more.
// HomeManager: quiet: boolean; moreWorkers: number; lastReport?: string.
// HomeWorker: doing?: string.
```

`HomeGo` needs a destination for a manager's Reports.

## 4. New copy

None of these are in `docs/UX-SPEC.md`; add them there when the slice lands.

- Usage: *N more, all fine*, *N more, 1 close to its limit*, *N more, N close to their limits*, *week*
- Feed: *… finished*, *… is working*, *… is waiting for you*, *… failed*, *… wrote …*, *by …*, *by …,
  then archived*, *and N earlier report(s)*, *N other boxes started or stopped*, *Show N more*
- Managers: *N workers working*, *N worker(s) waiting on you*, *nothing to do until …*, *N more
  workers*, *Last report …*
- Computers: *N of them hold … GiB*, *N more*

## 5. Slices

Each can merge alone. 1 fixes most of the screenshots by itself.

1. **Home stops stretching and the feed folds.** Rules 1 and 2.
2. **Names without status.** Rule 3.
3. **Agent icons.** `AgentKind`, five host icons, `Avatar agent=`.
4. **Usage card.** Section 1, on top of 3.
5. **Computers as rows, managers as lines, the wide layout.** Rules 4 to 6.

## 6. Acceptance

Usage card:

- Codex at 81% (5-hour) and Claude at 38%, both running: two rows, Codex first, close, with its reset.
- Claude at 38% (5-hour) and 91% (week): one row, *91% week*, close.
- An agent with no running box at 30%: no row. At 80% of its 5-hour window: a row.
- A reading with only a weekly window: a row.
- The same config name on two computers: one row, the higher pressure.
- A passed reset: *—* and *Awaiting update*, never close.
- Three agents: three rows, no rest line.
- Four agents, the two lowest not close: two rows and *2 more, all fine*.
- Four agents, three of them close: two rows and *2 more, 1 close to its limit*, semibold.
- Pressing anywhere on the card, the rest line included, opens Usage.

Icons: *Claude Code*, *Codex*, *Codex (team)*, *GitHub Copilot*, *pi* map to `claude`, `codex`,
`codex`, `copilot`, `other`. An OpenCode config whose reading says `codex` is `opencode`.

Home:

- Created, stopping, stopped, starting, idle for one box, and nothing else: no row of its own, counted
  in the roll-up.
- *done*, then *archived*: one row, *finished*, with *then archived*.
- The same box under three changing titles: one row.
- 500 entries over 40 boxes: 6 rows and *Show N more*; *Your computers* starts within 560 px of the
  top of the right column.
- Two managers and a long feed: the second manager card is as tall as its content.
- Six managers, two active, at 1500 wide: two cards side by side, four lines.
- Snap scenes in light and dark: `shell-home-busy`, `shell-home-wide`, `shell-home-narrow`,
  `shell-usage-card`.

## 7. Open questions

- Can the server send a box's status separately from its name? Until it does, Rule 3 is a guess at
  its wording.
- Two different accounts for the same agent on two computers merge into one row if their configs
  share a name. Is that common enough to show the computer's name?
