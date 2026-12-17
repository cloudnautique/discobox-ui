# Act 6 chat spike recordings (slice 1)

Recorded 17 Dec 2026 from three disposable `test-` boxes, created with `discobox run -d --no-source`
(no source, credentials, or GitHub), driven over HTTP, then archived:

| Fake id | Agent | Used for |
| --- | --- | --- |
| `box-1` | Claude Code (2.1.x, Sonnet 5.5, auto mode) | every `claude/` file |
| `box-2` | Codex CLI 0.178 (YOLO mode) | every `codex/` file |
| `box-3` | Codex, second box | the stopped-box steps in `codex/sending.json` |

## How they were made

**The box's own identity can't read hooks.** With `--discobox-api` (the sandbox role), the server refused
`GET agent/harness-hooks`, `GET agent/watch` and `GET agent/exec-events` with
`403 sandbox role permission required`. `agent/execs`, `…/screen`, `…/input` and `…/wait` were allowed.

So hooks were read through `POST …/agent/execs/primary/wait`. Its answer carries the whole `HarnessHookLog`
that ended it. Each call names every known hook event (`hookEvents`, listed in the requests) and usually the
program states, and passes the previous `resumeAfter` as `until.after`, so it walks the records one at a time.
Passing an `after` earlier than the box's creation replays its history from the start. Nothing here is a real
`harness-hooks` page or `watch` frame.

The steps were run by a small Python driver (`/input`, `/wait`, `/screen`, and notes for what a person would
have seen, such as box state from `discobox admin box get`). Two stopped-box segments were done with `curl`
and written up by hand with the same requests and answers: `claude/sending.json` "stopped box", and
`codex/sending.json` "one call at a time". The run was then scrubbed by a script.

## File shape

```jsonc
{
  "agent": "claude" | "codex", "scenario": "...", "description": "...", "time": "...",
  "hookEvents": [ "SessionStart", ... ],          // every hook event the driver named, once per file
  "programStates": [ { "state": "idle" }, ... ],  // the program states it named, once per file
  "segments": [ { "segment": "label", "steps": [
      { "t": 0.13, "dt": 0.07, "kind": "http", "method": "POST", "path": "/agent/execs/primary/wait",
        "request": { "until": { "after": "...", "hookEvents": "*", "programStates": "*" }, "timeoutSeconds": 15 },
        "status": 200, "response": { "reason": "hook", "hook": { HarnessHookLog }, "resumeAfter": "..." } },
      { "t": 0.2, "kind": "note", "note": "what happened outside HTTP" } ] } ]
}
```

In a request, `"*"` stands for the file's whole `hookEvents` or `programStates` list, which is what was sent.
Short lists (one event) are written out.

Every `/wait` named 1 or 29 hook events, sent program states as `{ "state": … }` objects, and asked for at
most 20 seconds. Two things the client can send were never recorded, so how the server reads them is
unverified: an empty `hookEvents` together with `programStates`, and a `timeoutSeconds` above 20 (the client
caps it at 60).

There is no stored `harness-hooks` page. The hook records are the ones the `/wait` answers carried, in the
order the server recorded them (from each `/wait`'s nanosecond `resumeAfter`). The replay (`src/client/replay.rs`)
derives them, and serves them as a page. `createdAt` has whole seconds only and hook ids are random, so a reader
sorting by (`createdAt`, `id`) will reorder events within a second. The tests should expect that. Paths are
relative to `/projects/default/sandboxes/{box}`. `t` is seconds from the segment's start; `dt` is the
call's duration.

## Scrubbing

- Ids are replaced with stable fakes per file: `box-N`, `exec-N`, `evt-N`, `harness-N`, `tool-N`, `task-N`,
  and `id-N` for every UUID (session, turn, prompt, message ids). Claude Code's background task id is
  `task-N` everywhere it appears: `backgroundTaskId`, `background_tasks[].id`, and `tasks/<id>.output` inside
  paths and prompts.
- Every ISO timestamp is rebased so that `2000-01-01T00:00:00Z` is the file's first hook or step. Earlier
  times can appear: a screen's `outputAt` from before the first step, and `until.after` values that predate
  the box. Fractional
  digits are kept, so `resumeAfter` keeps its nanosecond form. Clock times on screens read `00:00`.
- Home paths are `/home/user`.
- The Codex background memory agent's prompt, tool input and output, and replies are replaced with
  `<scrubbed: …>`, since they can carry memory files. Their events keep their shape.
- Conversations are made up. A final scan found no user names, emails, hosts, tokens, real ids or real
  dates.

## Files (one per question in the brief)

| File | Question | Notes |
| --- | --- | --- |
| `*/reading.json` | 1 Reading | History from box start plus turns with tool calls. Claude: multi-piece `MessageDisplay`, last piece after `Stop`. Codex: memory agent interleaved |
| `*/watch.json` | 2 Watch | The 403s, then send → `UserPromptSubmit` → `Stop` latency |
| `*/sending.json` | 3 Sending | Idle; while working; stopped box (409 that starts the box) |
| `*/unsent.json` | 4 Unsent text | Screen with the draft (cursor column), then the merged prompt |
| `*/stop.json` | 5 Stop | Escape mid-tool: program `idle`, no `Stop` hook; then a normal turn |
| `*/question.json` | 6 Questions | Claude `AskUserQuestion` (answered), Codex `request_user_input_async` (left pending) |

Every file has at most about 55 steps and hooks together, well under the 200 limit.
