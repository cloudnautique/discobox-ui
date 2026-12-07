## Discobox live-terminal and live-update wire spec (for discobox-rune)

This is a read-only investigation. I changed nothing and sent no mutating requests to the live server. The live probes I ran were GETs only:
- `GET /projects/default`, `/projects` and `/projects/default/sandboxes/<self>/agent/execs` all returned 403. This box calls the API in the "sandbox role", which can't read its own record.
- `GET /projects/default/events` worked, and the SSE format below is confirmed against live output.

So the exec, service and screen JSON shapes come from the spec and code only; I could not check them live.

Source references use these repository roots.

- `D/` points to the [Discobox server and CLI](https://github.com/discobox-ai/discobox).
- `U/` points to the [SwiftUI app and its Go companion](https://github.com/cloudnautique/discobox-ui/tree/swift).

---

### 0. The `/api` prefix question

**The canonical server paths have no `/api` prefix. The `/api/...` paths are frozen aliases.**
- ADR `D/docs/adr/26-11-18-571-a-server-routes-path-says-who-answers-it-and-nothing-is-under-api.md` §1–2 sets the scheme:
  - `/projects/...` is answered by the server itself.
  - `/projects/{p}/sandboxes/{s}/agent/...` is forwarded to the sandbox agent.
  - `/projects/{p}/sandboxes/{s}/http/{port}/...` is forwarded as HTTP to a port in the box.
- §6 of the same ADR: old paths are aliases, rewritten before authentication, and will be removed in a later release.
- The alias table is `D/server/internal/server/legacy_server_routes.go:13-80`. It is an exact list, and any other `/api/*` path returns 404 (`:93-101`). It maps:
  - `/api/projects/{p}/sandboxes/{s}/execs[/{id}[/attach|/screen|/input|/wait|/logs|/events|/start|/resources…]]` to `/projects/{p}/sandboxes/{s}/agent/execs…` (`:43-54`)
  - `.../services…` to `.../agent/services…` (`:71-76`)
  - `.../tcp/attach` and `.../udp/attach` to `.../agent/{tcp,udp}/attach` (`:77-79`)
  - `/api/projects/{p}/events` to `/projects/{p}/events` (`:36`)
- The server then proxies `/projects/{p}/sandboxes/{s}/agent<suffix>` to the pool agent at `/api/project/{p}/pool/{pool}/sandboxes/{s}<suffix>` (`D/server/internal/server/sandbox_agent_terminals_proxy.go:331-347`, `D/server/internal/sandboxagentclient/client.go:43-49`).
- The sandbox agent's own document, `D/api/openapi/sandbox.yaml` (e.g. `:2300`, `:2448`), lists `/api/projects/{p}/sandboxes/{s}/execs…`. That is the agent's internal path, not something a client calls.
- Who uses which today:
  - The companion still uses the aliases: `U/Companion/internal/terminal/attach.go:80,182`, `bridge/bridge.go:263`, `events/events.go:59`, `forward/port_tunnel.go:117`.
  - The CLI does too: `D/cli/internal/cli/sandbox_execs.go:596`.
  - Both use canonical `/projects/{p}/sandboxes/{s}` for the sandbox record itself.

**For a new Rust client:** use the canonical `/projects/{p}/sandboxes/{s}/agent/execs…`, `/projects/{p}/sandboxes/{s}/agent/tcp/attach`, and `/projects/{p}/events`.
- **Uncertainty:** if you must support older registered servers, fall back to `/api/...` on a 404.
- The project id `default` resolved on the events route live. discobox-ui resolves `GET /projects/default` once and then uses the concrete id (`U/ARCHITECTURE.md`, "Swift conventions").

---

### 1. Exec model

**Endpoints** (`D/api/openapi/server.yaml`):
- List: `GET /projects/{p}/sandboxes/{s}/agent/execs` (`:11831`) returns `{"observedAt"?: date-time, "execs": [SandboxExec]}` (`:2725-2738`).
- One exec: `GET .../agent/execs/{id}` (`:11910`) returns a `SandboxExec`.

**`SandboxExec` fields** (`server.yaml:2561-2660`, `additionalProperties:false`):
- Required: `id`, `status`, `command[]`, `workdir`, `tty` (bool), `createdAt`.
- `status` is one of `installing | starting | running | exited | failed | lost`.
- Optional:
  - `startupCommand[]`: what was typed into the shell for harness terminals.
  - `env{}`, `user`, `unit`, `pid`, `exitCode`, `error`, `stopped`, `startedAt`, `exitedAt`.
  - `metadata{string:string}`.
  - `harnessId`, `currentHarnessId`, `primary` (bool).
  - `observedAt`: see below.

**`observedAt`** (`:2564`): present only when the server answered from the box's last posted inventory because the box isn't running. It is absent on a live answer. Treat any record carrying `observedAt` as stale: its `status` may still say `running`.
- The CLI applies this rule at `sandbox_execs.go:695-703`.
- The companion's attach precheck does too, at `bridge/bridge.go:272`.
- The list, single exec, services, tools and screen GETs never start a stopped box. They fall back to that inventory (`sandbox_agent_terminals_proxy.go:126-145,213-236`).

**How to classify an exec:**
- **Primary (agent) terminal:** `primary == true`, which the agent sets from `metadata.primary=="true"` (`D/sandbox-agent/terminal/service.go:606-615`). It also has `harnessId`/`currentHarnessId`.
- **Virtual id `primary`:** resolves to the current primary (`service.go:622`).
  - **Warning:** attaching to `primary`, or to an ended concrete terminal, relaunches it (`service.go:615-640`, `D/sandbox-agent/server/handler.go:159-205`).
  - discobox-ui refuses `primary` for attach and always uses the concrete id (`U/Companion/internal/terminal/attach.go:63-65`).
- **Shell:** discobox-ui's rule is `primary != true && metadata["tool"] == nil && tty && harnessId empty && currentHarnessId empty` (`U/Sources/DiscoboxCore/Models.swift:140`).
  - **Uncertainty:** a box with no harness runs harness id `shell` as its primary (`service.go:691`). That case is still caught by `primary == true`.
- **Service exec:** `metadata.serviceId` / `metadata.serviceName` (`D/sandbox-agent/services/manager.go:22`, `D/cli/internal/cli/tui_terminal.go:94-95`).
- **Monitor exec:** `metadata.monitorName` / `metadata.monitorInstanceId` (`D/sandbox-agent/monitors/reconcile.go:20-22`).
- **Client tool session:** `metadata.tool` (`tui_terminal.go:104`). discobox-ui titles it "Changes" for `ai.discobox.diff` (`Models.swift:134-139`).
- **Tab title fallback** (discobox-ui): "Agent" for the primary or any harness exec, otherwise the basename of `startupCommand[0]` or `command[0]` (`Models.swift:134-139`).
- **When input is allowed** (discobox-ui): `id != "primary" && status=="running" && observedAt==nil && tty` (`Models.swift:141`).

**`cols`, `rows` and `title` are not on `SandboxExec`.** Get them from:
- the screen endpoint (§3), or
- the sandbox record's `runtime.agentStatus.sessions[]`, which carries per-terminal `title`, `attacherCount`, `lastAccessedAt` and `programStatus` (`D/api/openapi/sandbox.yaml:968-1000,1083`). In `server.yaml` that object is untyped: `agentStatus: additionalProperties:true` (`:5263`).

---

### 2. Attach websocket

**URL:** `GET wss://<host>/projects/{p}/sandboxes/{s}/agent/execs/{execId}/attach?replay=true`
- Use `ws://` over a unix socket or iroh, with `Host: discobox.local`.
- `replay` is the only query parameter, read with `ParseBool` (`D/sandbox-agent/server/handler.go:180`, `D/sandbox-agent/execs/shim.go:518`).
  - `replay=true` asks for a repaint of the current screen on connect.
  - Both the CLI (`sandbox_execs.go:598`) and discobox-ui (`attach.go:80`) always send it.
- **Subprotocol: none.** The server calls `websocket.Accept` without subprotocols (`D/sandbox-agent/shimproxy/shimproxy.go:217-229`), so send no `Sec-WebSocket-Protocol`.
  - Only the separate `wstunnel` protocol uses `discobox-tunnel.v1` (`D/pkg/wstunnel/tunnel.go:41`), and that is not the exec attach.
- Auth uses the same headers as your other requests. Required scopes are exec write + read (`sandbox_agent_terminals_proxy.go:311-313`).
- **An attach is an "action" that autostarts a stopped box.** It waits for provisioning and has the pool start the box (`D/server/internal/resources/sandboxes/attach_wait.go:71-86`).
  - Before every dial, discobox-ui GETs the sandbox (needs `runtime.runtimeState=="running"`) and the exec (needs `status=="running"`, no `observedAt`, `tty`) (`U/Companion/internal/bridge/bridge.go:241-276`).
  - Do the same if you never want to wake a box.
- Rejections come back as a non-101 response with a JSON body `{"error":"…"}`: 404 for an unknown exec, 409 when the session is gone (`handler.go:189-201`).

**Transport framing (important).** The WS is a *byte pipe*. Both ends wrap it with `websocket.NetConn(…, MessageBinary)` (`shimproxy.go:229`, `sandbox_execs.go:1250-1255`, `U/.../terminal/attach.go:91`).
- Frame boundaries do **not** line up with WS messages. One message may hold several frames or part of one.
- Concatenate incoming binary payloads into a buffer and parse frames out of it.
- Send binary messages only; a text message breaks the pipe.
- discobox-ui caps reads at `SetReadLimit(20<<20)` (`attach.go:90`).

**Frame layout** (`D/pkg/execstream/frame/frame.go:93-140`):
```
[0]     u8   type
[1..5]  u32  big-endian payload length (max 16 MiB)
[5..]   payload
```

**Frame types** (`frame.go:20-72`):

| type | name | direction | payload |
|---|---|---|---|
| 0 | Input | C→S | raw bytes to the PTY (direct mode only; wrap in Action when resumable) |
| 1 | Stdout | S→C | raw output, ANSI included (TTY output is all Stdout) |
| 2 | Stderr | S→C | pipe execs only |
| 3 | Resize | C→S | JSON `{"cols":u16,"rows":u16}`, both > 0 |
| 4 | Signal | C→S | ASCII signal name, e.g. `INT`, `TSTP`, `CONT` (`D/pkg/execstream/client/session.go:416,434,563,577`) |
| 5 | Error | S→C | UTF-8 message; the server closes after it |
| 6 | Exit | S→C | JSON `{"status":"exited"\|"failed"\|…, "exitCode"?:int, "error"?:str}` (`frame.go:83-87`, `shim.go:808`) |
| 7 | CloseInput | C→S | empty; closes stdin and keeps output attached |
| 8 | Ready | C→S | empty; "my read loop is live". Replay is held until it arrives, or for 5 s (`D/pkg/execstream/host/stream.go:545`) |
| 9 | Session | C→S | resume handshake (below) |
| 10 | SessionOK | S→C | handshake reply |
| 11 | Action | C→S | positioned Input, Signal or CloseInput |
| 12 | Ack | S→C | u64 BE cumulative position applied |
| 13 | CloseOutput | n/a | tunnels only |
| 14 | Repaint | C→S | empty; re-sends the screen snapshot to this client only (`frame.go:44-72`) |

**Resumable session** (`D/pkg/execstream/resume/protocol.go`, `client.go`, `server.go`). This is what the CLI and discobox-ui use.
- The token is 32 random bytes, generated once per logical session and kept across reconnects (`client.go:101`).
- The **Session payload is 64 bytes**:
  ```
  u64 BE firstAvailable  (= lastAck+1; 1 initially)
  u64 BE accepted        (= last assigned position; 0 initially)
  [32]   token
  [16]   instance        (zeros on first connect, else the last SessionOK's instance)
  ```
- The **SessionOK payload is 24 bytes**: `u64 BE position-applied`, then a `[16] host instance` that is never zero.
  - If the instance changed (the terminal was revived in place), drop the pending actions. The host starts at your `accepted` (`client.go:490-507`).
- The **Action payload** is `u64 BE position (starting at 1, +1 per action)`, then `u8 inner type (0|4|7)`, then the inner payload (`protocol.go:155-170`).
  - Keep each action until an `Ack` with position ≥ it arrives, and retransmit unacknowledged ones after a reconnect.
- Resize and Ready are *not* positioned: re-send them on every new connection. Repaint is not retained (`client.go:204-213,309-342`).
- Once a Session is established, sending a bare Input, Signal or CloseInput is a protocol error (`host/stream.go:510-516`).
- The host keeps 64 sessions per process, evicting the least recently used inactive one (`server.go:25`).
- **Direct mode** (skip Session and send raw Input frames) is explicitly supported (`host/stream.go:510-513`). It is simpler but gives no dedupe across reconnects.

**Connection sequence** (discobox-ui; CLI equivalent):
1. WS connect.
2. Send `Session`, then read until `SessionOK` (an `Error` means rejected) (`client.go:380-410`).
3. Retransmit pending Actions, awaiting each Ack.
4. Send `Resize` with the current size. discobox-ui sends it before Ready "so replay lands at the right geometry" (`U/Companion/internal/terminal/terminal_delivery.go:133-145`, `terminal_recovery.go:34-37`).
5. Send `Ready`.
6. The replay arrives as one Stdout frame (`D/sandbox-agent/shimruntime/screen.go:293-335`). It contains, in order:
   - the OSC 1/2 titles,
   - the mode restore (mouse, bracketed paste, DECCKM),
   - either `ESC[?1049h ESC[H ESC[2J` plus the alt screen, or `ESC[?1049l ESC[H ESC[2J ESC[3J` plus the scrollback lines plus the screen,
   - `ESC[m` and the cursor position.
7. The server then jiggles the PTY size, so the program redraws itself (`runtime.go:177-200`).
8. Live Stdout follows.

**Resize** is always a Resize frame on the attach. There is no separate POST.
- The terminal has one size: the last one any attacher sent (`frame.go:50-60`).
- discobox-ui polls the local size every 250 ms and on SIGWINCH, sends only changes, and coalesces to the latest (`attach.go:283-345`).

**Keepalive:**
- The server pings every 30 s with a 10 s timeout (`D/sandbox-agent/execs/manager.go:1108-1109`).
- The CLI pings every 30 s with a 10 s timeout (`sandbox_execs.go:790-797`).
- discobox-ui pings every 15 s with a 5 s timeout and closes the connection on failure (`attach.go:92-112`).
- Answer server pings promptly. tungstenite does this automatically if you keep reading.

**Detecting exit:**
- An Exit frame (type 6), after which the server closes the WS.
- A late attacher to an already-exited exec still gets Exit after the replay (`host/stream.go:263-266`).
- If the WS drops without Exit, GET the exec:
  - `exited`, `failed` or `lost` means it is over.
  - `observedAt` present means the box is down; check the sandbox `runtimeState` (`stopped`, `stopping`, `suspended`) to decide whether to end.
  - Any other read failure is inconclusive, so keep retrying.
  - Sources: `U/.../terminal/attach.go:178-219`, `D/cli/internal/cli/sandbox_execs.go:680-730`.

**Read-only vs interactive:** there is no read-only attach mode on the wire.
- An attach always needs exec write scope and counts as activity: it holds the box's autostop for as long as it is open (`handler.go:184-188`).
- To "view" over an attach, send no Input. But your Resize still changes the size for everyone, so a viewer should probably send no Resize either. That is my inference.
- discobox-ui uses an attach for live terminals and the `/screen` endpoint for stopped or cached ones (`U/ARCHITECTURE.md` "Safety boundary", around lines 170-171).
- While a client is attached, the server's emulator does **not** answer DA1, DSR or DECRQM queries; your emulator must. The exception is the OSC 7501 feature query, which the server always answers (`D/sandbox-agent/DESIGN.md:1405-1420`).

**What discobox-ui does on disconnect** (`U/Companion/internal/terminal/attach.go:57-176,221-232`, `terminal_recovery.go`):
- Wraps the attach in `resume.Conn`.
- On each retry it first runs the observational checks above, then redials with `?replay=true`, reusing the token and positions.
- Backoff:
  - An on-screen pane gets one fast retry at 1–1.25 s.
  - After that: 30 s, 60 s, 120 s, 240 s, then 270 s, each plus up to 1/9 jitter.
  - The attempt count resets after 30 s of stable connection.
- It never replays user input that has no position, and never calls lifecycle routes.
- Output backpressure: a 32 MiB / 256-frame local queue (`terminal_delivery.go:17-19`). If it overflows, it closes the attach, waits up to 30 s for the consumer, writes `\x18\x1b[0m` to cancel any partial escape, and reattaches with replay. It gives up after 3 stalls.
- Status goes to a private FIFO as JSON lines `{"state":"connecting|connected|reconnecting|reconnected|disconnected|ended|output-stalled","error"?}` (`attach_status.go`). This is separate from the terminal bytes.

---

### 3. Screen endpoint

`GET .../agent/execs/{id}/screen?scrollback=N` (`server.yaml:12022-12067`). The response schema is `SandboxExecScreen` (`server.yaml:1163-1219`). It is **plain text, no ANSI and no cells**: each line is rendered from the emulator's cells and right-trimmed, and scrollback lines are `ansi.Strip`ped (`D/sandbox-agent/shimruntime/text.go:66-96`).

```
{ rows, cols, cursorRow, cursorCol (0-based), cursorVisible, title?, altScreen,
  lines: [string; rows], scrollback?: [string] (oldest first; none on alt screen),
  outputAt?, exited, observedAt? }
```

- Reading the screen never attaches, resizes or counts as activity, and it never starts a box.
- On a stopped box it is answered from the last posted screen, which has `observedAt` set and no scrollback.
- It returns 409 for an exec with no TTY, or one still `starting` (`D/sandbox-agent/server/terminal_io.go:23-50`).
- `sentAt` exists internally but is not in the published schema (`text.go:31`).
- discobox-ui never polls `/screen` during inventory refresh; it loads it explicitly for a saved-output pane (`U/ARCHITECTURE.md` "Terminal strategy").

#### Selection and box activity

| Operation | Desktop behavior |
| --- | --- |
| Sandbox inventory or metadata, including reported ports | Server-side reads used for selection and running-state checks. |
| Exec list and terminal metadata | Read terminal IDs and status, including saved records for stopped boxes. |
| Terminal `/screen` | Shows the last recorded output without starting or keeping the box awake. Use it for restored selections, stopped boxes and terminals that are no longer running. |
| Terminal `/attach` | Can start a stopped box and counts as activity. Selecting a running box or opening a running task attaches to its concrete running terminal. Stopped boxes require an explicit Start. Every dial checks the box and exec first. |
| Creating or starting an exec, including a shell or Changes tool | An agent action. The desktop checks that the box is running before creating or starting the exec. For a stopped task, Changes reads a saved tool terminal through the exec list and `/screen`. |
| Service list | The server can answer from inventory without starting the box. For a stopped task the desktop shows previously reported services and ports where available, with Start guidance. |
| Agent file reads and TCP/UDP port tunnels | File list, stat, and content can start a stopped box. Opening a tunnel can also start it. The desktop checks that the box is running before these requests. |

The running-state check and subsequent agent request are separate on this
wire protocol. An atomic guarantee against a concurrent stop requires a
server-side running-only operation.

[Server route classification](https://github.com/discobox-ai/discobox/blob/d67c8972a8cdab0546400c0d9ee1a0c339295b12/server/internal/server/sandbox_agent_terminals_proxy.go#L25-L107)
and [TCP/UDP tunnel handler](https://github.com/discobox-ai/discobox/blob/d67c8972a8cdab0546400c0d9ee1a0c339295b12/server/internal/server/sandbox_tunnel_proxy.go#L67).

---

### 4. Project event stream

**Request:** `GET /projects/{p}/events` with `Accept: text/event-stream` (`server.yaml:8496-8540`; handler `D/server/internal/server/sandbox_events.go`).
- The cursor goes in `Last-Event-ID: <int>`, which wins, or in `?lastEventId=<int>` (`:141-156`).
- A non-integer or negative cursor gets a 400.

**Stream contents:**
- The first block is `retry: 2000`.
- Events:
  ```
  id: <int64>
  event: sandbox.created | sandbox.updated | sandbox.deleted
  data: <one-line JSON SandboxEventData>
  ```
  (`:161-180`)
- **Checkpoint:** a block with only `id: N`. It moves your cursor and dispatches nothing.
  - It ends every initial or replay batch. Use it to know the "current state is complete".
  - While the stream is idle, one is sent instead of a ping when the cursor has advanced.
- **Reset:** `event: reset` / `data: {}` with no id. Drop all state; the events that follow are the full current state.
  - It is sent when the cursor is past retention or past the head. I confirmed this live with `lastEventId=999999999`.
- **Heartbeat:** a comment `: ping` every 15 s when idle (`:29`).
- The server polls the database every 500 ms.
- With no cursor, the stream sends the latest event for every sandbox (current state), then the checkpoint, then live changes.

**`SandboxEventData`** (`server.yaml:2174-2264`) is the sandbox's *whole* state, not a diff:
- Required: `projectId`, `sandboxId`, `name`, `at`, `desiredState`, `state`, `displayState`.
- Optional:
  - `runtimeState`
  - `errorMessage` (absent means cleared)
  - `program{state: idle|working|done|blocked|error, kind?: permission|question|auth, app?}`
  - `tags{}`
  - `parentSandboxId`
  - `createdBySandboxId`
  - `powerDownReason: idle|sleep|exit`
- `sandbox.deleted` carries the same shape.

**What discobox-ui does:**
- The companion's `--events` mode turns SSE into versioned JSON lines `{version:1, kind, id?, type?, data?, retry?}` (`U/Companion/internal/events/events.go:22-29,95-158`).
  - `kind` is one of `event | checkpoint | reset | heartbeat | retry | unsupported | error`.
  - 404 or 405 maps to `unsupported`.
  - It enforces a 128 KiB per-block limit.
  - It has a 50 s idle watchdog (`:46`).
- Swift's `ProjectEventReplay` (`U/Sources/DiscoboxCore/ProjectEvents.swift:136-185`):
  - **Stages** events (up to 16 MiB) until the first checkpoint, then publishes them as one atomic `.replace`.
  - After that, it applies `.update` / `.delete` per event (a delete is also `state=="deleted"`).
  - It ignores ids at or below its cursor.
  - On `reset` it clears and starts staging again.
  - If interrupted mid-replay, it retries from the beginning of that replay.
- Reconnect (`ProjectEvents.swift:190-227`): resumes from the last accepted cursor. The delay is `min(60, retryHint × 2^failures)` plus up to 20% jitter, where the hint comes from `retry:` (2 s); failures cap at 6 and reset on a heartbeat. On `unsupported` it stops and falls back to polling.
- Events only change sidebar and box state. "A box event never requests a live exec or service inventory" (`U/ARCHITECTURE.md`, around line 625).

**Polling cadence:**
- **Events live:** reconcile the full listing every 15 s when focused, 60 s when visible or for the active host, and 300 s otherwise (`PollingCadence.swift:36-39`, used at `ConnectionSession.swift:175`).
- **No events:** the inventory loop runs every 3 s (focused, active host), 10 s (focused, other host), 15 s (visible) and 60 s (hidden). Approvals run every 2, 5, 5 and 10 s (`PollingCadence.swift:44-55`).
- So your 3/15/60 s spec matches the active-host polling. With events live, relax to 15/60/300 s.
- Exec and service lists are fetched on selection, plus a 30 s / 60 s "details" loop for the active, visible host.

---

### 5. Services and port forwards

**Services list:** `GET .../agent/services` returns `{"observedAt"?, "services": [SandboxService]}` (`server.yaml:2739-2846`). Each service has:
- `id`, `name`, `status` (`stopped | starting | running | exited | failed`)
- optional: `description`, `path`, `fileName`, `ports[]` (ints), `declaredPorts[{port, protocol?: http|https|tcp|udp}]`, `problem`, `execId` (stable across restarts), `pid`, `exitCode`, `startedAt`, `exitedAt`, `error`

Service logs: `.../agent/services/{id}/logs`, or attach to its `execId`.

**Live port list:** comes from the sandbox record, `GET /projects/{p}/sandboxes/{s}`, field `runtime.agentStatus.ports[]`. Each entry is `{port, protocol: http|https|tcp|udp|unknown, addresses[], declared?, firstSeenAt, serviceId?, serviceName?}` (`sandbox.yaml:608-660`).
- `serviceId=="ai.discobox.desktop"` is the desktop viewer.
- The companion's `--forward` mode re-reads this every 2 s (`U/Companion/internal/forward/forward.go:43-74,130-157`).

**Reaching a port in the box:**
- **HTTP route:** `https://<server>/projects/{p}/sandboxes/{s}/http/{port}/…` (`D/server/internal/server/sandbox_http_proxy.go:18-19`).
  - This is an action with sandbox-http scope, so it may start the box (`:36`).
  - It goes through the pool agent to the container IP. Per `D/sandbox-agent/server/tcp_attach.go:24-26`, a service bound only to 127.0.0.1 is likely unreachable this way. That is my inference from that comment.
- **TCP tunnel** (what `--forward` uses): WS `GET .../agent/tcp/attach?host=<h>&port=<n>`, or `.../agent/udp/attach` for UDP (`U/.../forward/port_tunnel.go:101-123`, `D/sandbox-agent/server/tcp_attach.go:34-50`).
  - The dial happens inside the box's network namespace, so `localhost` works. discobox-ui picks the host from `addresses` (`port_tunnel.go`, `dialHostForPort`).
  - No subprotocol. Same byte-pipe framing as the attach, direct mode (`port_tunnel.go:125-131`):
    - write bytes as Input (0) frames,
    - half-close with CloseInput (7),
    - read Stdout (1) frames,
    - CloseOutput (13) is the remote half-close,
    - Error (5) is a failure.
  - UDP uses one frame per datagram, up to 64 KiB.
  - **Uncertainty:** I did not trace the UDP framing or the exact TCP Exit/Error ordering in full.
- `pkg/wstunnel` (`discobox-tunnel.v1`) is a different tunnel, and nothing in the paths above uses it.

---

### 6. Input key mapping (discobox-ui and server)

- discobox-ui hands keys to Ghostty, which does standard xterm/kitty encoding. The companion pipes raw PTY bytes into Input frames in reads of up to 32 KiB (`terminal_delivery.go:150-170`).
- **Overrides** (`U/Sources/DiscoboxDesktop/GhosttyTerminal.swift:617-624`, matching the CLI's `paneKeymap` at `D/cli/internal/tui/pane.go:472-475`):
  - Shift+Enter sends `ESC CR` (`\x1b\r`).
  - Ctrl+Enter sends LF (`\n`).
  - The reason: Claude Code turns extended keyboard protocols off, so a modified Enter would otherwise read as submit.
  - Plain Ctrl chords are claimed so menus don't eat them (`:651-658`).
  - Cmd+C, Cmd+V and Cmd+A are local copy, paste and select-all.
- **Typed Ctrl-C** is sent as byte 0x03 through Input, not as a Signal frame. Local SIGHUP or SIGTERM detaches without signalling the remote (`U/ARCHITECTURE.md` "Terminal strategy").
- **Bracketed paste:** wrap in `ESC[200~ … ESC[201~` only if the program set mode 2004. You learn that from the stream; the replay re-sends the modes.
  - Strip embedded markers first. The CLI pane strips `\x1b[200~`, `\x1b[201~`, `\x9b200~` and `\x9b201~` repeatedly, in one linear scan (`D/termpane/termpane.go:717-760`).
  - The server's own `/input` route does the same with `\x1b[201~` (`D/sandbox-agent/shimruntime/text.go:131-139`).
- **Modified special keys** (CLI termpane, `D/termpane/keys.go:60-110`):
  - `CSI 1;<mod><final>` for arrows, Home and End.
  - `CSI <n>;<mod>~` for Insert(2), Delete(3), PgUp(5), PgDn(6) and F5–F12.
  - Alt goes in the modifier parameter for these keys, not as an ESC prefix.
  - Unmodified cursor keys follow DECCKM: `ESC O x` in application mode, `ESC [ x` otherwise.
- **Server named-key table** for `POST .../input`, which you can reuse as a reference (`text.go:146-190`):

  | key | bytes |
  |---|---|
  | Enter | `\r` |
  | Tab | `\t` |
  | Escape | `\x1b` |
  | Backspace | `\x7f` |
  | Delete | `\x1b[3~` |
  | Arrows / Home / End | `ESC[` or `ESCO` + `A/B/C/D/H/F` |
  | PageUp / PageDown | `\x1b[5~` / `\x1b[6~` |
  | C-a … C-z | 0x01 … 0x1a |

- **The "OSC 7501 status FIFO strip" premise doesn't hold.** discobox-ui has no OSC 7501 handling and strips nothing from the stream; no match for 7501 anywhere in `U`.
  - Its "status FIFO" is the private connection-state channel described in §2, and it carries no terminal bytes (`U/docs/DEVELOPMENT.md:69`, `attach_status.go`).
  - OSC 7501 (Program Status Protocol) passes through raw to your emulator. The server parses it on its side and exposes it as `program` / `programStatus` (`D/sandbox-agent/DESIGN.md:1346-1360`).
  - You may want to ignore unknown OSCs. The "strip" that does exist is the paste-marker strip above.
  - The companion writes local-only OSC 10, 11, 12 and 4 palette sequences to its own PTY, never to the remote (`U/Companion/internal/terminal/terminal_appearance.go`).

---

### Open uncertainties

1. **Alias lifetime and older servers.** The `/api` aliases will be removed in some later release. Older servers may lack the `agent/` paths, so add a 404 fallback if you need to support them.
2. **Exec, service and screen JSON were not verified live.** The sandbox role got 403 on every sandbox read, so those shapes come from the spec and code only.
3. **The HTTP route can't reach loopback-only binds.** That is inferred from a code comment.
4. **Whether a viewer should send Resize** is a judgment call, not something the protocol decides.
5. **UDP tunnel framing details** were not traced fully.
6. **Your 3/15/60 s polling figures** match only the active-host column. The "other host" and approvals intervals differ, as listed in §4.