# PsychoScript kit snapshot comparison

The first baseline at `e610fc1` rendered 149 scenes in each theme. Upstream added
`main/shell-sidebar-wide` before integration. The comparison below uses the
rebased parent `ca79600` and kit revision `242a049`, with 150 scenes per theme
and the same scene set on both builds.

Both builds used the CI profile. The captures used the discovery and render
commands from `.github/scripts/rune_snapshots.py` with explicit `--theme light`
or `--theme dark`. Each demo window rendered with `--snap` and `--settle`.
The comparison used image dimensions and decoded RGBA pixels.

The first pass matched **279 of 300** renders exactly. All timestamp, countdown,
and archive differences matched pixel for pixel on rerenders with the same
clock or the same fixture state. That leaves **294 exact matches** and **six
renders that differ only in their randomly suggested GitHub App names**. There
were no kit-attributed pixel differences.

| Window / scene | Light pixels changed | Dark pixels changed | Cause and verification |
| --- | ---: | ---: | --- |
| main / audit | 576 | 554 | The audit log displays wall-clock seconds. Matched with a fixed clock. |
| main / recovering | 2,118 | 2,118 | The reconnect delay has process-ID-seeded jitter. Matched with the same countdown. |
| main / shell-archived | 95,704 | 95,732 | The asynchronous demo archive can complete before or after capture. Both states rendered identically across the two builds. |
| main / shell-panel-docked | 158 | 160 | The activity timestamp uses wall-clock minutes. Matched with a fixed clock. |
| main / shell-panel | 158 | 160 | The activity timestamp uses wall-clock minutes. Matched with a fixed clock. |
| main / shell-worker-panel | 158 | 160 | The activity timestamp uses wall-clock minutes. Matched with a fixed clock. |
| main / shell-usage | 0 | 326 | The quota update labels use wall-clock minutes. Matched with a fixed clock. |
| main / usage | 280 | 280 | The quota update labels use wall-clock minutes. Matched with a fixed clock. |
| settings / github-add-app | 853 | 1,320 | The suggested app name has a random six-character suffix. The difference is confined to its text field. |
| settings / github-app-step-two | 1,359 | 1,158 | The suggested app name has a random six-character suffix. The difference is confined to the heading text. |
| settings / github-app-unfinished | 1,053 | 975 | The suggested app name has a random six-character suffix. The difference is confined to the app name text. |

The first-pass hashes cover each sorted PNG name, its dimensions, and its
decoded RGBA bytes.

| Theme | Before SHA-256 | After SHA-256 |
| --- | --- | --- |
| Light | `e84f898a8ae09477d107d6d4131e9f9c1feb907cc915be0ae4b36aebd35a68ed` | `1fbbb8c28c3650917e783f4d51bfa326f8a085954698f6e7cc2fd80b01d11f22` |
| Dark | `6c07abaf308d70c70179363e497c7d3d79f0010abbd9f6f7a4fc7471ac73328a` | `d67be9e727d1bfc3a30dcf753e8118045150a246c902611761b8a81525298ed8` |
