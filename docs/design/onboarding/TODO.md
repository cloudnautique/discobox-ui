# Onboarding: what's left to build

The prototype (`discobox --demo`) fakes everything below. This is what it would take to make
onboarding real: the harness and the agent that drives onboarding, and the two form paths
behind it, start from a factory and start without a repo. Items are in priority order within each section, and the sections are in the order
they unblock each other.

Each item is tagged:

- **[app]**: this repo only (Rust and PsychoScript).
- **[server]**: Discobox server routes, storage or the egress proxy.
- **[mcp]**: the Discobox MCP server the onboarding agent calls.
- **[rune]**: the UI toolkit.
- **[factory]**: conventions for factory repos, and the demo factory itself.
- **[decide]**: a product decision, needed before the work it blocks.

"Exists" means the client already has an operation for it (`src/client/api.rs`).

## P0: the factory path, end to end

These make "Start from a factory" work against a real computer.

1. **[decide] Name and publish the demo factory.** The prototype uses `discobox-ai/factory-demo`
   as a placeholder. Choose the org and name, make it public, and keep it tiny: one
   `FACTORY.md`, two questions, the assess-the-repo job and three recurring jobs.
2. **[factory] Define the factory format.** We need a minimal, versioned convention:
   - `FACTORY.md`: the manager's standing instructions, read by the harness at start.
   - A machine-readable questions block (front matter or `factory.yaml`), so the app and the
     MCP server can render the same questions. Each question has an id, kind (repo, choice,
     schedule, text), label, default and help.
   - The jobs it offers (id, title, description, default schedule) and which job runs first.
   - The access it needs, as credential policy files (`roles/*.json`, as `discobox-access
     --policy` takes them), so the access step can list needs from the factory, not from a
     hard-coded GitHub row.
   - Answers are written into the box (for example `.discobox/factory-answers.json`), so the
     manager reads them the same way however it was set up.
3. **[server] Read a factory before cloning it.** The app needs the questions and access needs
   at step 2, before any box exists. Options: a server route that fetches and parses a factory
   repo at a ref (`GET /agent/factories/inspect?repo=…`), or the app reading it over the GitHub
   API. The server route is better: it can use a clone credential, and the MCP server can reuse
   it.
4. **[server] Tell a public factory from a private one.** The prototype treats anything outside
   `discobox-ai/` as private. Real: try an anonymous `git ls-remote`; on auth failure, ask for
   clone access. Return "not found or private" without leaking which.
5. **[app] Wire the walkthrough to real data.** Replace the prototype's fixed factory list,
   questions, jobs and privacy rule with what (3) and (4) return. Steps stay as they are:
   Factory → its questions → Access → Review & start.
6. **[app] Create the manager box from the factory.** Exists: `CreateBox` with `repository`,
   `prompt`, `payload` and the `discoboxAPI` manager-access flag. Set the factory repo as the
   source, put the target repo and the answers in the payload (or a second source,
   `-i`-style), and tag the box `factory=` and `repo=`. The prototype already sends these
   tags to the demo computer.
7. **[server] A second source for the target repo.** The manager's own source is the factory;
   the repo it works on must be cloned beside it. Either the create request takes extra
   sources (as `discobox run -i` does) or the manager clones it itself with its GitHub grant.
   **[decide]** which. Extra sources are simpler for the user, since nothing has to be asked
   twice.

## P0: credentials for the factory path

8. **[server] Clone access for a private factory.** A credential used by Discobox itself at
   source-delivery time, not by the box: route `GET github.com/owner/factory.git/**`, never
   delivered into the box. Check whether today's source delivery can take a secret binding,
   and add it if not. **[decide]** whether a pasted clone token is saved for reuse (the
   prototype saves it as "GitHub · factory clone").
9. **[app] The clone-access sheet.** Built in the prototype (`AddCloneCredential`, purpose
   `clone`). Wire it to `CreateSecret` (exists) and the binding from (8).
10. **[server] Discobox API access, scoped to its own boxes.** Today manager access is a
    on/off flag (`harnessLaunchDefaults.v1` → `discoboxAPI`). The design promises "create,
    start and stop its own worker boxes, read their terminals, nothing else in the project".
    Confirm the server enforces that (the box skill says a manager can act only on boxes it
    created), and add a cap on concurrent workers if we want to show one.
11. **[app] Discobox API as a setup row, not a flag.** The access step shows it as a credential
    the user allows. Map Allow and Undo to the `discoboxAPI` flag on create, and show it on the
    Credentials page next to the GitHub grants.
12. **[server] GitHub push and review scopes as routes.** The sheet offers "Push branches and
    open pull requests" and "Review and approve pull requests". Express them as credential
    policy files (git-receive-pack on the repo, `POST …/pulls`, `POST …/pulls/*/reviews`,
    `PUT …/pulls/*/merge` if approving includes merging) and confirm the egress proxy can hold
    them to one repo.
13. **[decide] Is "approve" also "merge"?** "Review and approve" reads as a review verdict. If
    managers should merge, that is its own scope with its own wording.
14. **[server] Read-only delegation default.** Carried over: can a grant share only its GET
    routes with workers? The access step now defaults to sharing push and review.

## P0: onboarding driven by an agent

Onboarding starts by setting up a harness (screens 20 and 21), and from then on the agent drives
it in a chat or terminal pane (22 to 28). It starts from the user's own work: it asks what
repository to start with, asks to read it, reports on it, asks what to do, and only then offers a
manager and asks for write access. This replaces "Set it up with Claude" over MCP: the
agent runs inside Discobox, in an onboarding box, and calls Discobox's actions as tools. It still
needs the tools listed in (19), served to the agent instead of to an outside Claude.

15. **[app] Harness setup, for real.** A list of supported agents (Claude Code, Codex, Gemini CLI
    to start), each with how to install it, how it signs in, and its API key's credential name
    and route (`AGENT_KEYS` in `src/app/prototype.rs`). The check runs the agent once,
    non-interactively, in the onboarding box and shows its answer or its error. **[decide]**
    whether the harness is also what managers use by default (the screen says they can).
16. **[app][server] Agent sign-in inside a box.** The agents' own sign-in opens a browser or
    prints a URL and code. The app has to surface that from the onboarding box (open the URL on
    this computer, show the code) and notice when it finishes. An API key instead is an ordinary
    credential (exists), routed to the provider only, so the box holds a stand-in.
17. **[server] The onboarding box.** A box made for onboarding, from an image with the agents
    and the Discobox tools installed, holding the harness's sign-in. **[decide]** whether it is
    kept after onboarding (to answer "add another manager" later) or archived, and whether it
    counts against the user's box quota.
18. **[app][factory] The onboarding prompt.** What the agent is told, versioned with the app and
    written into the onboarding box as the instructions file each agent reads on start
    (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`), plus a first message to begin. It says: open by
    asking which repository or project to start with; ask for read-only access before reading
    and explain it; report on issues, pull requests and CI, lead with what stands out, and ask
    what the user wants; dig into that before proposing anything; propose a manager only to keep
    at what the user asked for, and ask for write access only then; explain each thing before
    asking; offer suggestions through `ask_user` so the app can show them, but accept free text;
    never ask for a secret in chat (secrets only go in through Discobox); and stop and say so
    when a tool is refused. A factory may add its own onboarding notes, read
    with `read_factory`, but cannot override these rules.
19. **[server] The agent's tools.** A Discobox MCP server inside the onboarding box (all three
    agents speak MCP), with a token for this onboarding only. As the prototype's conversation
    calls them:
    - `list_factories`, `read_factory(repo)`: suggested and recent factories; a factory's
      questions, jobs and access needs (server route from 3).
    - `list_repos`, `resolve_repo(text)`: repositories this computer has seen, and turning what
      the user typed into one.
    - GitHub reads (issues, pull requests, Actions runs and logs) through the read-only grant the
      user approved, for the report and for digging in. The report's shape (counts, stale and
      unlabelled, reruns, flaky tests, slowest job) should be a tool too, `report(repo)`, so
      every agent produces the same card.
    - `ask_user(question, choices)`: shows choices in the app. The answer comes back as the
      user's message.
    - `create_box(name, factory, repo, job)`: proposes the manager box. Returns a pending card;
      the box is created only when the user presses *Create box* (see 20).
    - `request_access(box, kind, reason)`: files an approval for GitHub on the repo, the
      Discobox API, or clone access, answered only in Discobox (exists: `Approvals`,
      `Answer`). Returns its id and status.
    - `get_status(box)`, `start_manager(box)`, `get_report(box)`: what's pending; start it
      once its access is answered; the first report, to summarise.
20. **[server] What it may do without asking.** Enforced by the token, not only the prompt:
    - **Without asking:** read factories, repositories this computer knows, its own setup's
      status and reports; ask questions; file access requests. Reading a private repository
      needs the read grant the user approved, which is read-only and held by the onboarding
      box.
    - **Only after a card the user confirms:** create a box, start a manager. The tool returns a
      pending action and the app's confirm runs it, so a prompt injected through a factory or a
      repo can't skip the confirmation.
    - **Never:** answer or grant an approval, read a credential's value, touch boxes it didn't
      create, push to a repository. Denied tool calls show in the conversation.
21. **[app] The conversation pane.** The terminal is the agent's own TUI (the live terminal
    exists). The chat view needs the session as structured events: messages, tool calls and
    results, and `ask_user`/confirm cards. **[decide]** read each agent's streaming JSON output,
    or use one protocol across agents (the Agent Client Protocol is a candidate). Replies are
    free text as well as choices; the prototype only offers choices.
22. **[app] Cards in the conversation.** Render pending `create_box` confirmations and access
    requests as cards (Approve, Deny, Details… to the approval sheet), and keep what needs the
    user pinned under the conversation, since a script can't scroll a view to its end yet.
    **[rune]** stick-to-bottom scrolling for the chat.
23. **[app] Fallbacks.** If the harness check fails, or the user prefers, the forms (screens 14
    to 17) do the same setup. *Change it in the form* on the box card opens them pre-filled
    with the agent's answers.
24. **[decide] Cost and accounts.** Onboarding runs on the user's agent account or key. Say so on
    the harness screen, and show usage if the agent reports it.

## P1: app work that isn't blocked

25. **[app] Factory field validation and lookup state.** A "Checking…" state while (3) runs, and
    errors for "not a factory" (no `FACTORY.md`) and "can't reach it".
26. **[app] Port the walkthrough from the prototype to the real shell.** The prototype keeps its
    own state (`src/app/prototype.rs`). Move setup, approvals and managers onto the app's real
    state and jobs, view by view, as CLAUDE.md asks (parity tests before removing Rust views).
27. **[app] Managers as real objects.** Find managers from box tags (`manager`, `factory`,
    `repo`) and parentage, rather than prototype state, so a manager made elsewhere (CLI, an agent)
    shows up in the sidebar with its workers under it.
28. **[app] The empty-manager path.** Keep it as it is. Its Add repo needs (6) and (7), and
    probably a factory choice once a factory is what defines the jobs.
29. **[app] Live worker terminals.** A worker's terminal shows what it is doing when opened,
    and doesn't update while open in the prototype. Real boxes fix this for free.

## P2: later

30. **[factory] Factory versioning.** Pin a manager to the factory commit it was made from, and
    offer "update from factory" when it moves.
31. **[server] Factory catalogue.** An org-level list of approved factories for
    `list_factories` and the Factory step.
32. **[app] Local factories.** A factory from a local checkout, once local sources can be pushed.
33. **[app] Switch the onboarding agent.** Changing agent after onboarding started (the
    prototype fixes it) means a new session; decide what carries over.

## Open questions

- Is a manager's job list owned by the factory (so editing jobs means changing the factory),
  or by the manager once made (the factory only seeds it)? The prototype assumes the latter.
- Does a factory pick the harness, or does the user? The prototype says "Claude · Automatic
  placement" either way.
- Should one factory be able to define several managers (for example "web" and "infra"), and
  ask which to create?
- Should the onboarding agent be able to start the manager with GitHub still pending, as
  "Decide GitHub when it asks" does in the forms? The prototype starts it once both requests
  are answered, approved or denied.
- Is the onboarding agent the same session that later answers "what is my manager doing?", or
  does onboarding end when the manager starts?
- What happens when the Discobox API is denied? The prototype starts the manager without
  workers: it reports but can't run jobs. Is that useful, or should start be refused?
