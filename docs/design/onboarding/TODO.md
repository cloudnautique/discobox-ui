# Onboarding: what's left to build

The prototype (`discobox --demo`) fakes everything below. This is what it would take to make
the three first-run paths real: start from a factory, start without a repo, and set it up with
Claude. Items are in priority order within each section, and the sections are in the order
they unblock each other.

Each item is tagged:

- **[app]**: this repo only (Rust and PsychoScript).
- **[server]**: Discobox server routes, storage or the egress proxy.
- **[mcp]**: the Discobox MCP server.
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

## P1: set it up with Claude (MCP)

15. **[mcp] Build the Discobox MCP server.** Remote (streamable HTTP) so the `claude mcp add
    --transport http discobox <url>` line and Claude apps' custom connectors both work. It
    runs on, or next to, the Discobox server. **[decide]** where it is hosted and its URL
    scheme; the prototype's `https://<computer>.discobox.local/mcp` is a placeholder.
16. **[mcp] Authentication.** OAuth (the MCP authorization flow), so Claude signs in to
    Discobox in the browser and the user picks the computer and project. No pasted API keys.
    The token it gets must not be able to grant credentials (see 19).
17. **[mcp] Tools**, as the prototype's conversation shows them:
    - `whoami`: the computer, project and user it is connected as.
    - `list_factories`: suggested and recently used factories, with public or private.
    - `inspect_factory(repo)`: its questions, jobs and access needs (server route from 3).
    - `create_manager(factory, answers, name)`: creates the manager as a draft, not started.
    - `request_access(manager, kind, justification)`: files an approval request for the
      Discobox API, GitHub on the repo, or clone access. Returns its id and status.
    - `get_setup_status(manager)`: what is still pending, so Claude can poll or wait.
    - `start_manager(manager)`: starts it once its required access is answered.
    - `get_report(manager)`: the first report, once ready, so Claude can summarise it.
18. **[server] Draft managers.** `create_manager` needs a manager that exists before it starts,
    so approvals can name it and the app can show it as "Setting up with Claude". Today a box
    is created and started together. **[decide]** draft box, or a separate setup object that
    becomes a box on start.
19. **[server] Approvals filed on the user's behalf.** Requests made through MCP land in the
    same approval queue (`Approvals` and `Answer` exist) and are answered only in Discobox.
    Claude can't answer them. They need a requester that is a draft manager, not a running box.
20. **[app] Show MCP setup progress live.** The Claude page's progress card (connected, picked a
    factory, answered the questions, access n of 2, started) needs a server-side setup status
    the app polls or is pushed. Replace "Simulate Claude" with that. Keep the simulated mode for
    `--demo`.
21. **[app] Reflect a connected MCP client.** Show which Claude clients are connected to this
    computer and allow disconnecting them, probably under Settings.

## P1: app work that isn't blocked

22. **[app] Factory field validation and lookup state.** A "Checking…" state while (3) runs, and
    errors for "not a factory" (no `FACTORY.md`) and "can't reach it".
23. **[app] Port the walkthrough from the prototype to the real shell.** The prototype keeps its
    own state (`src/app/prototype.rs`). Move setup, approvals and managers onto the app's real
    state and jobs, view by view, as CLAUDE.md asks (parity tests before removing Rust views).
24. **[app] Managers as real objects.** Find managers from box tags (`manager`, `factory`,
    `repo`) and parentage, rather than prototype state, so a manager made elsewhere (CLI, MCP)
    shows up in the sidebar with its workers under it.
25. **[app] The empty-manager path.** Keep it as it is. Its Add repo needs (6) and (7), and
    probably a factory choice once a factory is what defines the jobs.
26. **[app] Live worker terminals.** A worker's terminal shows what it is doing when opened,
    and doesn't update while open in the prototype. Real boxes fix this for free.

## P2: later

27. **[factory] Factory versioning.** Pin a manager to the factory commit it was made from, and
    offer "update from factory" when it moves.
28. **[server] Factory catalogue.** An org-level list of approved factories for
    `list_factories` and the Factory step.
29. **[app] Local factories.** A factory from a local checkout, once local sources can be pushed.
30. **[app] Agent sign-in in the Claude path.** Decide whether the MCP path should also check
    the harness sign-in, and how it says so in chat.

## Open questions

- Is a manager's job list owned by the factory (so editing jobs means changing the factory),
  or by the manager once made (the factory only seeds it)? The prototype assumes the latter.
- Does a factory pick the harness, or does the user? The prototype says "Claude · Automatic
  placement" either way.
- Should one factory be able to define several managers (for example "web" and "infra"), and
  ask which to create?
- For the Claude path, should Claude be able to start the manager with GitHub still pending,
  as "Decide GitHub when it asks" does in the walkthrough? The prototype starts it once both
  requests are answered, approved or denied.
- What happens when the Discobox API is denied? The prototype starts the manager without
  workers: it reports but can't run jobs. Is that useful, or should start be refused?
