# Post-merge and deferred work

What the review rounds on the new shell left open on purpose. Ids are review ids: `cx`, `cc` and `sec` are the three
reviewers of the first rounds, then `cx2`/`cc2`/`sec2`, `cx3`/`cc3`/`sec3`, `cx4`/`sec4`, `cx5` and the PR #93 review
(`F1`–`F4`). Each reviewer numbered separately, so read an id with its prefix. Nothing here blocks the merge. The
working log this was taken from lived outside the repo.

## Needs a person with a real machine or server

- **macOS Metal build**: confirm the release build uses Rune's patched wgpu (sec:M-h/t12). macOS CI often gets no runner.
- **Keychain and Credential Manager**: a platform-store `PlatformFailure` now refuses and never mints a second
  identity (sec:M-c/t7). Check the denial path on a Mac, and on Windows Credential Manager.
- **No-EGL GPU skip**: the three GPU tests must skip cleanly on a box with no EGL (cc:Tests). Not reproducible here.
- **Server team (sec2:t19)**: inline Allow once is refused unless `requesterSandboxId` is absent or equals the target
  `sandboxId`. If the server never files a request for another box, this is only hardening. If it does, the card
  must name the target.
- **Unverified server contracts**: the OAuth `/refresh` rotate JSON string (cc:t46); demo and real meta/purge
  preconditions differ (cc:t48, demo-only).
- The by-id secret-request body was checked against a real server (read only) and carries the list row's fields, so
  the fail-closed `changed_since_shown` compare is sound. Nothing to do.

## Fingerprints and confirmations

- **Server key in fingerprints** (cx3:t5, t6): the Home card fingerprint (`words.rs`) and the Recognise ids don't carry
  the server key. It needs ids that overlap across servers.
- **Review-only and reconnect context** (cx4:t7, t11): `AccountRow` identity should carry the App and orgs, the ended
  banner its kind and count, Activity's Review-only `shown` its title and worker, Home's card the manager
  attribution and branch. Review opens its own sheet, so none of these authorises a grant on its own.
- **Server generation** in the approval fingerprint (cc2): overlaps the server-identity items below.
- **Scoped Allow** has no loopback test of the context-fingerprint branch.
- **F3 (PR #93)**: a press during a secret deletion does nothing and says nothing. Cosmetic.
- **F4 (PR #93)**: `live` needs the host's project resolved. A reply that arrives while the project is momentarily
  unresolved is treated as "project changed". Fail-closed; not reproduced.

## Server identity and the ledger

- Origin server key through the harness check, sign-in and staging (cx2:t1, t2, t5, t6, t7, t17, t95).
- Ledger key for named endpoints and for refused discovery (cc2:M2, cx2:t66); the ledger has a multi-process race
  (cx2:t10).
- `FlowLease` is keyed by process, not by server identity.
- `api::destroy` still doesn't require proof, and the destroy guard test's syntax coverage could be broader (cc2:M1,
  cx2:t8, t9). Reply shape validation (cx2:t11, t12).

## Architecture left unfinished

- **Visibility**: 249 `pub(crate)` feature fields are read by views or `*_glue.rs`; 40 of them are read by a
  non-view, non-feature module (`NewBox` host, catalog, creating and harness; `Resources.busy`; `Forward`;
  `WorkspaceExtras.tools`; `Pane.changes`; `Browser.preview`, which views mutate). Next is accessor work (cc2:M8,
  cx2:t18).
- `Host::transport()`, the remaining `pub(crate)` roots, and rule-10 demo branches (cc2:M8).
- cx:t66: typed approvals still return raw JSON. A larger API change.
- cx:t98: serialisation happens before the cache check. That is Rune's deferred model closure.
- `jobs.rs` `spawn` should `catch_unwind` (cx3).
- Moved items that used to be private became `pub(super)` in the `client`, `ui/psycho` and `app` splits. Review
  them if one needs to be tighter.
- 21 files are between 500 and 800 lines (tests or single-concern modules). None is over 800.

## Product decisions

- **Recognise existing managers** (sec:t4/t60): built as a ticked list. Managers beyond the 20 listed stay
  unrecorded; a "show more" or paging is a possible follow-up.
- **Harness settings page** in the new shell: today they open the Settings window. A harness detail page is the
  planned feature module.
- **"Clean up" button** for check-box leftovers made by the old build: not built.
- **Weekly-only quota label** (cx:t85) and frame serialisation (cx:t97–t99): see code comments.
- cx:t96 and cc:F13/t43: name and tags at create are demo-only; making the demo ignore them broke 15 onboarding
  scenes that use tagged fixtures. `CreatedReply.tags` fixes the real path.
- cc:F4: the "created state is lost after a restart" case needs a ledger lookup of managers per conversation.
- A `BoxRemoved` effect for a left-alone sign-in box (display only).

## Lows left as they were

- cc:t44 (`calm_refusal` rewrites every error: wording), cc:t55 and t57–t61 (UI nits), cc:t75–t78 (dead code),
  cc:t25–t29 (GitHub secret copies, `slow_down` interval, setup doc, Remove confirm, lenient prefs parse), sec:t5
  (Rune key behaviour unverified), sec:t6 (a demo scene keeps the real ledger; scenes never reach a server).
- cc3 L-b, L3, L5.
- `psycho/model/*.ts` have trailing whitespace. It is ts-rs's own output. A post-process would race the parallel exports
  and the start-up model comparison.
- No test can set an ambient `DISCOBOX_DESKTOP_PREFS` safely (`set_var` is unsafe in edition 2024). `prefs::path()`
  panics under test instead.

## Process notes

- `cargo test` must never reach a real server: `hosts::configured`, `choose_server`, `Servers::load`, `Prefs::load`
  and `prefs::path` panic under test, and the ledger has no file path under test. Keep it that way.
- The principles the fixes follow are in `docs/REVIEW.md`: P1 (a rendered action carries what the person saw and
  fails closed), P2 (a reconnect retires in-flight UI state; replies to performed actions still reach the feature),
  P3 (a held press can't land on something else: every confirm control is keyed by what it was drawn with).
