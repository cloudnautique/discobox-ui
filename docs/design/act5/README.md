# Discobox Act 5 handoff

The usage card for every agent, an icon per agent, and a Home that holds up on a busy day. It builds
on Act 4, which merged in #92.

Start with `SPEC.md`: rules, sizes, data models, new copy, five slices that can each merge alone, and
acceptance checks. Slice 1 (Home stops stretching, the feed folds) fixes the most on its own.

| Path | What it is |
| --- | --- |
| `SPEC.md` | The spec |
| `tokens.json` | The Act 4 tokens, with the agent colours added under `harnessHue` |
| `icons/` | Five agent glyphs, 24 grid, 2.2 stroke, `currentColor`. Original drawings, not vendor logos |
| `boards/png/` | Boards 14 to 17 at 2560×1920 |

| Board | Shows | Spec |
| --- | --- | --- |
| 14 | Usage card states, light and dark; agent icons | 1 and 2 |
| 15 | Home on a busy day, dark | 3, rules 1 to 3 and 5 |
| 16 | Home on a wide window with five managers | 3, rules 4 and 6 |
| 17 | How the feed folds; Home in one column | 3, rules 2 and 6 |

Live: [storyboard canvas](https://claude.ai/artifact/MSXDddyj8kKKymuYayoczF) (last row) and the
[Act 4 design doc](https://claude.ai/artifact/VCmq9MxMhn7R8PVPF5Vh2i). Both are private until their
owner shares them.

The handoff also had `boards/html/` (the same boards, for a browser) and `boards/generator/` (which
redraws them); they are not copied here. The handoff itself was design only; Act 5's slices
implement it.
