# Onboarding and day one: wireframes

Status: **proposal for review**. Nothing here is wired into the app. These are wireframes for
the first piece of a wider visual revamp. They are low-to-mid fidelity, greyscale with one
accent.

The question they answer: what happens between connecting to a Discobox computer and having a
manager box that does useful work on a repo, and how a first-time user gets credentials into it
without having to understand the proxy first.

- [Flows](#flows)
- [Revised again: an agent sets you up](#revised-again-an-agent-sets-you-up)
- [Revised: start from a factory, or with Claude](#revised-start-from-a-factory-or-with-claude)
- [Screens](#screens)
- [How credentials work, for this design](#how-credentials-work-for-this-design)
- [Decisions](#decisions)
- [Open questions](#open-questions)
- [Design direction](#design-direction)
- [How these were made](#how-these-were-made)

## Flows

```mermaid
flowchart LR
  A[Connect a computer] --> B{Any manager?}
  B -- no --> HA[20 Harness:<br/>agent, sign-in, check]
  HA -- Start onboarding --> AG[22 What should we start with?<br/>you type a repo]
  AG --> AR[23 Approve read access]
  AR --> RP[24 Its report:<br/>issues, PRs, CI]
  RP -- you say what to do --> DG[25 It digs in, proposes a manager]
  DG --> AA[26 Approve the manager's access]
  AA --> AD[27 Manager started] --> J
  HA -- Set up with forms instead --> C[14 First run:<br/>choose a path]
  B -- yes --> K[11 Task view]
  C -- Start from a factory --> D[15 Factory]
  D -- private factory --> D1[Add clone access]
  D1 --> D
  D --> Q[16 The factory's questions:<br/>repo, job, schedule, name]
  C -- Start without a repo --> E2[Jobs: none yet]
  Q --> F[17 Access:<br/>Discobox API + GitHub]
  E2 --> F
  F -- Add… --> G[05 Add GitHub access]
  F -- How credentials work --> H[06 Explainer]
  G --> F
  F -- Continue / Decide GitHub when it asks --> I[Review & start]
  I -- clones the factory and the repo --> J[08 First assessment running] --> R[09 First report]
  I -- no repo --> N[10 Manager without a repo] -- Add repo --> J
  C -- Set up with an agent --> HA
  R -- Make it a job --> K
  K -- a box asks --> M[12 Approval moment]
  K --> P[13 Credentials page]
```

1. **First run: the harness.** After connecting, a computer with no manager opens on the
   harness: choose the agent (Claude Code, Codex, Gemini CLI), sign it in or attach its API key
   as a credential, and check that it runs. From then on **the agent drives onboarding** (6).
   The forms (*Start from a factory*, *Start without a repo*) are the fallback.
2. **Manager setup from a factory.** A four-step walkthrough: Factory, the factory's questions,
   Access, then Review & start. A *factory* is a template repo that defines the manager; see
   below. *Start without a repo* is the same walkthrough with the factory step skipped and no
   questions to answer.
3. **Credentials.** Two matter: the Discobox API, so the manager can manage itself (create,
   start and stop its own worker boxes), and GitHub on the repo it works on, to push and to
   review and approve pull requests. A private factory adds a third, clone access, asked for
   only when the factory needs it. GitHub can be granted up front or approved when the manager
   asks. The explainer is one click away from every credential surface.
4. **First assessment.** The factory's first job is always "Assess the repo". The user watches
   it work, then gets the report. **The report is the payoff**: it should be worth reading on
   its own, and every suggestion in it turns into a recurring job with one click.
5. **Ongoing.** The manager page with today's task rail and inbox, evolved. Approval requests
   reach you there, as a banner on the manager, as a "Needs you" row in the sidebar, and as a
   task card in the rail.
6. **Onboarding with the agent.** The agent from (1) runs in a box of its own and talks to you
   in a chat (or its terminal). It opens with a question, "What repository or project should we
   start with?", and you answer in your own words. It asks to read that repository, reads it,
   and reports: open issues, pull requests, CI and its reruns. Then it asks what you'd like to
   do, digs into it, and offers a manager to keep at it. What you must decide is a card it
   raises: read access, the manager to set up, and the manager's access, each with Approve,
   Deny and Details… (the full approval sheet). It can ask for access but never grant it.

What's left to build to make this real is in [TODO.md](TODO.md).

## Revised again: an agent sets you up

Onboarding no longer starts with forms. The first step sets up a **harness**, the agent
onboarding runs on, and from then on that agent walks you through the rest in a conversation.
Forms are only the fallback ("Set up with forms instead", screens 14 to 17) and the confirmation
step: the cards the agent raises. This replaces "Set it up with Claude" over MCP (the old screens
18 and 19): the agent runs inside Discobox, so there is nothing to connect from outside.

Screens 20 to 28 are `--snap` scenes of the working prototype (table under
[Working prototype](#working-prototype)).

### 20 · Harness: choose the agent

![Harness](20-harness.png)

Step 1 of 2, full window with no sidebar. Three parts, each ticked when done:

- **Agent**: Claude Code, Codex or Gemini CLI. Fixed once onboarding starts.
- **Sign it in**: the agent's own sign-in (its login stays in the onboarding box), or an API
  key.
- **Check it runs**: start the onboarding box, install the agent, sign in, ask it to say hello.
  *Start onboarding with …* waits for the check.

"Set up with forms instead" goes to the forms.

### 21 · Harness: an API key

![Harness, API key](21-harness-key.png)

A key is saved as an ordinary credential (`Anthropic API key`, routed to `api.anthropic.com/**`
only) and shows on the Credentials page. The box gets a stand-in, never the key.

### 22 · "What should we start with?"

![The agent asks](22-agent-asks.png)

Step 2 of 2 is a chat. The agent opens by asking what repository or project to start with. You
type the answer (owner/repo, a GitHub URL, or a short name it has seen), or pick a suggestion
above the field. It has no GitHub access yet, and doesn't ask for any until it needs it. "So
far" on the right tracks: repository, read access, report, what to work on, manager, its access.

### 23 · It asks to read the repository

![Read access](23-agent-read.png)

It looks the repository up, says it's private, and asks for **read-only** access, explaining what
that covers and that it never sees the token. The request is a card in the chat (and in Needs
you and the Inbox), asked by the `onboarding` box. Deny it and it works from public data only.

### 24 · Its report, and "what would you like to do?"

![Report](24-agent-report.png)

It reads issues, pull requests and CI runs (each a tool call), then reports: open issues and how
many are stale or unlabelled, open pull requests and how many wait on review, and CI on main,
with reruns, the flaky test behind them and the slowest job. It points at what stands out and
asks what you'd like to do. Type anything; the suggestions are CI, issues and pull requests.

### 25 · It digs in, and proposes a manager

![Dig in](25-agent-dig.png)

It digs into what you asked about and says what it found (here, the flaky test behind four of
nine reruns). Then it offers to keep at it: a manager in a box of its own, with a standing job
from what you asked for. The card shows the name, computer, repository, standing job and source:
*Set it up*, or *Change it in the form*.

### 26 · The manager's access

![Access](26-agent-access.png)

Only now does it ask for write access: GitHub push and review for the manager (shared with its
workers) and the Discobox API for its worker boxes, each explained and each a card. The
conversation folds what came before so the latest exchange is in view; the Terminal tab (27)
shows all of it.

### 27 · The same, as its terminal, and done

![Terminal](27-agent-terminal.png)

![Done](28-agent-done.png)

Chat and Terminal show the same session; cards waiting on you are pinned under the terminal.
Once both are answered it starts the manager, which appears in the sidebar with its first job
running; *Open web-manager* goes to its page. The chat keeps listening.

## Revised: start from a factory, or with Claude

The first pass treated "Start from a repo" as "pick a repo to watch". That was wrong. You start
from a **factory repo**: a template repo that defines the manager itself, its standing
instructions (`FACTORY.md`), the questions it asks before it starts, and the jobs it can run.
The manager's box clones the factory as its own source and works from its instructions. The
repo it works on comes from the factory's questions. The prototype suggests
`discobox-ai/factory-demo`; **that name is a placeholder** until the demo factory exists.

Screens 02, 03, 04 and 07 below show the first pass and are superseded by these, which are
taken from the working prototype (`--snap` scenes `proto-setup-*` and `proto-claude-*`).

### 14 · First run: three paths

![First run, revised](14-first-run-factory.png)

The third card is now *Set up with an agent*, which opens the harness (20).

### 15 · Setup: factory

![Setup, factory](15-setup-factory.png)

- The demo factory is suggested and public. Your own can be picked or typed (`owner/repo` or a
  Git URL).
- A **private** factory shows a *Clone* row, Needed, with its route
  (`GET github.com/owner/factory.git/**`). Add… opens the add-access sheet in its clone form:
  read-only, this repo only, no sharing. A public factory never asks.
- "Skip: start an empty manager" is the empty-manager path.

### 16 · Setup: the factory's questions

![Setup, questions](16-setup-questions.png)

What `FACTORY.md` asks, rendered as a form: which repository to work on, the recurring job and
its schedule, after the fixed first job (assess the repo). The manager's name follows the repo.

### 17 · Setup: access

![Setup, access](17-setup-access.png)

- **Discobox API**, Needed: lets the manager create, start and stop its worker boxes and read
  their terminals, and nothing else in the project. Allow, or Undo. Continue waits for it.
- **GitHub on the repo**, Needed: push branches and open PRs, and review and approve them.
  Add… opens the add-access sheet (05) with those scopes, shared with workers by default.
  "Decide GitHub when it asks" defers it to an approval (12).
- Clone access, if the factory needed it, shows as Ready. Claude sign-in still points to
  Settings.

Review & start then lists the factory, the repo it works on, jobs, agent, Discobox API and
GitHub. Starting creates the box from the factory repo; its terminal shows it cloning the
factory, reading `FACTORY.md`, cloning the repo and starting the assessment.

### 18, 19 · Set it up with Claude (superseded by 20 to 28)

These showed Claude connected from outside over a Discobox MCP server, with the conversation in
Claude and approvals in Discobox. The agent now runs inside Discobox and drives onboarding
itself; the tools it would call are the same (TODO.md).

## Screens

### 01 · First run: choose a path (first pass; see 14)

![First run](01-first-run.png)

- Home shows a single decision instead of an empty box list. The other nav items are dimmed
  until a manager exists, but they still work.
- "Set it up with Claude" is visible but disabled with a **Coming soon** pill, so people learn
  the option exists. A later version can link to the MCP setup.

### 02 · Setup: repository (superseded by 15 and 16)

![Setup, repository](02-setup-repo.png)

- One field takes `owner/repository` or a Git URL, with recent repos as chips. After a lookup it
  shows "Found · public · Go".
- **"Skip, add a repo later"** in the footer is path 1. It continues with no repository.
- The card "A folder on this computer?" states the current limit plainly: servers build from a
  remote Git URL, and the app can't push a local checkout yet.
- The right-hand "Your manager" panel fills in as you go (see 03 and 07).

### 03 · Setup: job (superseded by 16)

![Setup, job](03-setup-job.png)

- "First: assess the repo" is fixed, and it runs once, right away.
- Then one recurring job from presets: *Triage new issues* (suggested), *Keep pull requests
  moving*, *Watch CI on main*, or *Write my own*. Each preset says what it never does without
  asking.
- A schedule and the harness. Harness is today's harness picker.

### 04 · Setup: credentials (superseded by 17)

![Setup, credentials](04-setup-credentials.png)

- The manager's needs are listed from the jobs you picked. Each row shows a state (**Needed**,
  **Ready**, **Optional**, *Managed in Settings*), a plain-language reason, and the route it
  implies, in mono.
- Agent sign-in (Claude) appears as a row, but it links to Settings → Harnesses. People kept
  confusing agent sign-in with box credentials, so the row says where each one lives.
- **"Decide when it asks"** is a real choice, not a skip. The manager starts, and the first
  request arrives as an approval (12).
- "What happens when you add one" gives the three-sentence version of the model.

### 05 · Add GitHub access

![Add GitHub access](05-credential-add.png)

The sheet asks four numbered questions, so a first-time user can answer them top to bottom:

1. **Where the token comes from**: paste a token, use one you saved, or use the server's.
2. **Where it works**: checkboxes in plain language, with the routes they produce shown below.
   "Edit routes" opens today's route editor for people who want the details.
3. **For how long**: today's duration presets.
4. **Sharing**: whether the manager's workers may use it. That is delegation.

### 06 · How credentials work (explainer)

![Credentials explainer](06-credentials-explainer.png)

- One diagram: inside the box → Discobox egress proxy → allowed host, with the rejected case
  ("Anywhere else → stand-in only") drawn next to it.
- Five ideas, one sentence each: *A stand-in, not the secret*, *Routes decide where it works*,
  *Boxes ask, you decide*, *Managers can share, within limits*, and *Access runs out*. Next to
  them is a "Where tokens come from" card, which also says agent sign-in is separate.
- It lives under Credentials. The walkthrough, the add sheet, the approval sheet and the
  Credentials page all link to it.

### 07 · Setup: review & start (first pass)

![Setup, review](07-setup-review.png)

Every choice appears once in plain words, with Edit beside it. "Discobox API" (today's
*Manager access*) is described by what it allows: "Lets the manager start and stop its own
worker boxes."

### 08 · First assessment, running

![Assessment running](08-assessment-running.png)

- A checklist of the steps the assessment takes, with counts as they come in ("38 of 63").
  Below it is a short live tail from the agent and a link to the full terminal.
- "You can leave this page": the user gets a notification when the report is ready.
- "Access in use" shows what the manager holds and says it will ask for anything else.

### 09 · First report (the payoff)

![First report](09-assessment-report.png)

- One summary paragraph leads, with the finding in words ("Reviews are the bottleneck…").
- Four numbers: open PRs, open issues, labels and going stale. The one that needs attention is
  in the accent colour.
- Pull requests waiting on someone, how labels are used (bars plus a finding about overlap and
  unused labels), and what is going stale.
- **What next?** Each suggestion has **Make it a job** and **Run once**. A field at the bottom
  lets you ask the manager about the report.

### 10 · Manager without a repo (path 1)

![Manager without a repo](10-no-repo-manager.png)

The empty state offers the one action that unlocks the rest, *Add repo*, which goes straight to
the first assessment. While there's no repo, the manager can still take one-off jobs.

### 11 · Task view (ongoing)

![Task view](11-task-view.png)

This evolves today's task rail and work inbox rather than replacing them:

- **Sidebar.** Primary nav on top. Below it, the work inbox grouped as today: **Needs you** and
  **Working**, now with the manager listed between them.
- **Manager page.** A header (name, status, repo) and tabs: Overview, Reports, Jobs, Terminal,
  Files. Overview shows a banner when someone is waiting on you, then jobs with their schedules
  and last runs, the latest report, and activity.
- **Task rail.** Today's rail: "Tasks · N", cards with a status light, the issue or PR link,
  **Review approvals (1)**, and Services. One addition is a "Shared access" footer showing what
  the manager has delegated.

### 12 · The approval moment

![Approval moment](12-approval-moment.png)

The design follows the questions a first-time user actually has:

| They wonder | The sheet answers |
| --- | --- |
| Who is asking, and why now? | "terraform-manager wants to use GitHub. It asked 2 minutes ago, while running ‘Triage new issues’." |
| Why does it need this? | **Its reason**, quoted from the request (`justification`) |
| What exactly am I giving? | **Credential**, **Where it works** (plain words plus the route), **For how long** |
| Does anyone else get it? | **Sharing**, off by default |
| Can it leak my token? | **The box gets**: "A stand-in token. Your real token never enters the box." |
| What happens if I approve, or deny? | The side panel: what it can and can't do, until when, and what Deny means |

The primary button names its effect: **Approve for 8 hours**. The buttons are Later, Deny and
Approve, as today.

### 13 · Credentials page

![Credentials page](13-credentials-page.png)

The page answers "where do credentials live afterwards". Each row shows a credential, where it
came from (*Pasted Dec 4*, *Server · set by admin*), who uses it and where, and when it expires.
Pending requests sit on top. This replaces the Settings → Credentials pane as the main surface;
Settings can link here.

## How credentials work, for this design

The copy above rests on this model. It is drawn from the client code (`src/approvals.rs`,
`src/ui/approvals.rs`, `src/credentials/`, the new-box sheet's help text) and
`docs/UX-SPEC.md` §2.21–2.24. Anything marked *(assumed)* needs a server-side check.

- **Sentinel delivery.** A box receives a placeholder ("Protected placeholder", delivery
  `sentinel`). The egress proxy replaces it with the real secret on requests to an allowed
  destination. Raw env and raw file delivery exist when the server sets `allowRaw`. The design
  keeps them under "Change scope…" and never offers them by default.
- **Routes and scopes.** A credential's routes are hosts, plus optional methods, paths, GraphQL
  operations, MCP tools, body and WebSocket places (`credentials/routes.rs`). A grant may be
  narrower than the credential's routes.
- **Request, then approve.** A box files an approval request (kind `credential`, with `use`
  and/or `delegate` parts and a `justification`). A human answers it against the
  `approvalContext` fingerprint, so the answer is rejected if the request changed in the
  meantime.
- **Delegation.** A `delegate` part lets the requester pass access on to other boxes. Existing
  access that was itself delegated can't be replaced by the box's own approval. "Never more than
  the manager has" is our wording of that rule *(assumed to hold at the server)*.
- **Expiry.** Each grant has a lifetime: preset durations, No expiry, or Automatic, capped by the
  credential's `maxBindingTTLSeconds` or `maxGrantTTLSeconds`.
- **Where tokens are stored.** Pasted tokens are created with `createSecret` on the selected
  computer *(assumed: stored server-side, and never written into a box)*.

## Decisions

1. **The manager is the first-class object.** Home, nav and the task view are organised around
   managers. Boxes stay reachable under Boxes, but a new user doesn't start there.
2. **The first job is fixed: assess the repo.** Every manager produces something worth reading
   within minutes, and the report seeds the recurring jobs.
3. **A walkthrough, not a sheet.** Today's new-box sheet packs everything into one 560 pt
   dialog. The walkthrough spreads the same fields over four steps, with a summary that fills in
   as you go. The sheet stays for plain boxes.
4. **Two ways to grant, one model.** Granting up front (05) and approving on demand (12) use the
   same four ideas (source, where, how long, sharing) and the same wording, so learning one
   teaches the other.
5. **Plain language first, routes second.** Every grant leads with a sentence ("Labels and
   comments on acme/terraform-provider-acme") and shows the route in mono under it.
6. **Agent sign-in is shown, then pointed elsewhere.** It appears in the credential list so
   nobody looks for it, and it links to Harnesses.
7. **Sharing is off by default in approvals.** During setup it defaults to on (read-only),
   because a manager that can't hand read access to its workers isn't much use. Both defaults
   are proposals.
8. **Evolve the task view.** The rail, its cards, "Review approvals (N)" and the inbox's Needs
   you and Working groups all stay. New are the manager page around them, a waiting banner, and
   the shared-access footer.

## Open questions

1. **Jobs and schedules.** Is a job the manager's standing prompt, or something the server
   schedules (cron-like) and the manager runs? The wireframes assume schedules the app can
   display and run on demand.
2. **Where does the report live?** As a file in the manager's box (rendered in a Reports tab),
   or as a server-side object the app can list?
3. **Do we derive the needed credentials from jobs?** Screen 04 lists GitHub as Needed because
   triage writes labels. Can presets declare routes, or should we show only "GitHub" and let
   the first request refine it?
4. **Read-only delegation by default during setup.** Is that the right default, and can the
   server express "share only the GET routes"?
5. **Token storage wording.** Can we promise "stored by your Discobox computer, never inside a
   box" for every server type, including remote and admin-configured ones?
6. **Deny behaviour.** The approval copy says the box "carries on without it and tells you what
   it skipped". Is that true for current harnesses, or does the request block?
7. **Local checkout.** Until a local checkout can be pushed, is the "push it to GitHub first"
   note enough, or should path 1 be the recommended route for local-only work?
8. **Navigation.** Should Home, Managers, Inbox, Boxes and Credentials replace the current
   sidebar header and filters, or sit above them? This touches every screen, so it should be
   settled before porting.
9. **Agent path.** Resolved: it is the main path (20 to 28), and the forms are the fallback.
   How the onboarding agent gets its prompt and tools, and what it may do without asking, is in
   [TODO.md](TODO.md).
10. **Name.** Do we say "manager" everywhere, including where the API and today's UI say "Manager
    access" and "Discobox API"?

## Design direction

The aim is calmer, more spacious, more legible screens: fewer borders, more type hierarchy, one
accent used only for what needs you.

**Layout**
- A 232 pt sidebar with primary nav on top and a contextual list below. From Rune's
  `examples/cursed-settings`: sidebar 232, nav rows 28–30 at radius 6–7, an icon tile plus label.
- Content padding of 28–48 pt horizontally. Page headers are a title, then a muted one-line
  description (cursed-settings uses px40/pt32).
- A right column (300 pt) for context that fills in or summarises: the setup summary, "What
  next?" and the task rail. This is the Claude Projects pattern of a main column with a context
  panel beside it.
- Modal sheets of 600–860 pt on a scrim, with header, body and footer separated by hairlines.
  The layout follows Rune's `examples/settings` and `examples/launcher` dialogs (radius 10–12,
  padding 18–24, buttons right-aligned).

**Type scale** (`kit.tsx`, `T`)

| Role | Size / weight | Use |
| --- | --- | --- |
| Display | 24 / 600 | Page and step titles |
| Title | 17 / 600 | Sheet titles, the manager name |
| Headline | 13 / 600 | Card and row titles |
| Body | 13 / 400 | Lead paragraphs, primary values |
| Callout | 12 / 400 | Rows and secondary copy |
| Caption | 11 / 400 | Metadata |
| Label | 10.5 / 600, uppercase | Section labels (Rune's SECTION, 11.5 / 600, at the app's density) |
| Mono | 11.5 JetBrains Mono | Routes, tokens, commands |
| Number | 26 / 600, tabular | Report metrics |

This keeps today's 12 pt callout and 10.5 pt caption for dense lists. It adds the larger sizes
the app lacks now, so pages have a clear top.

**Spacing.** A 4 pt grid: 4, 8, 12, 16, 20, 24, 32. Rune's `rune-core` tokens are S1–S3 = 4, 8,
12 and S6 = 24. Cards pad 14–16, sections are 20–24 apart, and row heights are 32–44.

**Radii.** 6 (controls), 8 (buttons and fields), 10 (inner lists), 12 (cards), 14 (sheets).
These are Rune's SM, MD and LG (6, 8, 12) plus one step up for sheets.

**Colour.** The wireframes are greyscale plus one accent (violet, close to today's Studio
accent `#805EB8`). The accent is reserved for the primary action, "needs you" state, the
current step, and the one metric that wants attention. Running, done and idle use ink,
outline and spinner, not colour. Real colours come from `theme::Palette`. Status colours
(success, warning, danger) return in the visual pass.

**Components** (all in `design/onboarding/kit.tsx`, sized for reuse)
- Buttons (primary, secondary, ghost, disabled), 32 pt and 26 pt small. Primary uses the accent
  fill, as in Rune's settings example.
- Pills: 20 pt, radius 10, accent or neutral. Status dots: filled for done or attention, a ring
  for idle, a spinner for working. From Rune's `examples/showreel` deploy scene (environment pill
  and status column).
- Cards: radius 12, a 1 pt hairline, no shadow. Accent cards use a tinted fill and an accent
  border.
- List-in-a-card with hairline separators, after `examples/settings` and cursed-settings
  sections.
- A vertical stepper with numbered circles that turn into ticks. Rune has no stepper, so this is
  new and could go upstream to rune-kit.
- A meter: an 8 pt bar on a well. It is close to `examples/todo`'s 4 pt progress bar and
  rune-kit's `Progress`.
- Letter tiles: 22–40 pt, standing in for icons. From cursed-settings' 22 × 22 item tiles.
- Fake fields, selects, radios, checks and toggles. In the real port these are rune-kit's
  `TextField`, `Select`, `RadioGroup`, `Checkbox` and `Switch` (or the app's Rust widgets, as
  host nodes).

**References**
- *Rune examples*: settings, cursed-settings, launcher, showreel/deploy, todo, rune-kit. Their
  patterns and numbers are cited above.
- *Claude Projects*: a main column plus a context panel, quiet cards, and generous headings.
- *Factory's desktop app* (factory.com; factory.ai redirects there): I could only read its public
  docs, which describe sessions grouped across projects and machines, with previews and review
  beside the session. Nothing here copies its UI. The relevant idea is that review and results
  sit next to the work that produced them, which the report and task rail do.

## How these were made

The wireframes are TSX under `design/onboarding/`, rendered by real Rune layout with the app's
PsychoScript engine, palette hook and host nodes (`icon`, `spinner`). The renderer is a
test-only harness, `src/ui/psycho/design.rs`. It loads `design/onboarding/scenes.tsx` into its
own script VM and renders each export listed in `scenes.json` offscreen. It uses the same
headless GPU path as the `parity_*` tests, at 2× scale, in the demo `State`.

```sh
cargo test design_onboarding -- --ignored       # writes docs/design/onboarding/*.png
npx -p typescript@5.9.3 tsc -p design/onboarding
```

It doesn't use the app's `--snap` path. That path renders `ui::view` (the real app), and
pointing it at design scripts would have meant changing production views. The harness gives the
same layout, with no production code touched. It needs a GPU adapter (lavapipe on Linux, as in
CI). The scenes use static fixture data, never a server.

To seed a real view from a scene: move its component into `psycho/<view>/`, replace the fixture
data with a model from `src/ui/psycho/<view>.rs`, swap the `C` greys for palette roles, and
follow `docs/PSYCHOSCRIPT.md` → Porting a view.

## Working prototype

`discobox --demo` opens on a working version of this design (`--classic` for the old layout).
Everything is fake and in-process; nothing reaches a server. To try it on a Mac next to
Discobox, build **Discobox UI Next** ([NEXT.md](NEXT.md)): the same prototype as its own app,
which starts on sample data and reloads the TSX from a folder.

| Where | What |
| --- | --- |
| `src/app/prototype.rs` | State and behaviour: the setup walkthrough, the manager, approvals, credentials, and the fake clock that plays the assessment and the workers after it. Data only: no UI copy. |
| `src/ui/psycho/prototype.rs` | The typed model the script reads: that state, with times as ages in seconds. Also the two Rust pieces: `protoField` (text fields) and the sheet overlay. |
| `psycho/prototype/copy.ts` | The words: option lists, the assessment's script, and how ages, expiries and access are said. |
| `psycho/prototype/*.tsx` | Every screen, in PsychoScript. Changes go through `dispatch({ type: "proto", op })`. |
| `psycho/prototype/harness.tsx` | Step 1, the harness: agent, sign-in or API key, and the check, played on the prototype's clock. |
| `psycho/prototype/agent.tsx` | Step 2, onboarding with the agent: the chat (or terminal) with a text field, the report, the cards it raises, and what's set up so far. What was said is data (`Beat` in prototype.rs, which also reads what you type with simple rules); its words are `beatLines` in copy.ts. Its requests are real prototype approvals. |

Text inputs and the modal overlay stay in Rust, as CLAUDE.md asks.

### Boxes in the new shell

There is one sidebar, scripted (`shell.tsx`): Home, Inbox and Credentials; what needs you; your
managers, with "+" to start another, and the worker boxes each runs nested under it; and every other box as a tree, children
under their parent (`parentSandboxId`). Choosing a box opens it with a scripted header (`boxes.tsx`:
name, state, repo and branch, Files, Desktop, Details, Start or Stop) over the classic
workspace's live parts, which Rust places under it (`ui::prototype_live`): the agent terminal
and shell tabs or the file browser, and the inspector. A manager's Terminal and Files tabs do
the same under the manager's header.

The boxes are real demo boxes. Starting a manager asks the demo computer for a box of its own
(`CreateBox`, named after the manager, with its factory repo as the source), and each worker it starts gets a box under the manager's
(`parentSandboxId`), so the classic view, the chooser and the inspector all see them. Their agent
terminals open on what they are doing. Boxes you start yourself stay under Boxes: a manager does
not claim them. "Start over" archives and purges the boxes the prototype made
(`src/app/prototype_boxes.rs`).

Terminals, files and the inspector redraw every frame, so they sit beside the memoized scripts
rather than inside them as host nodes. The classic overlays (chooser, command palette, new box,
action sheets) are mounted by both shells, and app shortcuts are routed from state, so they work
on every screen; choosing a box with the chooser (⌘K, Ctrl+Shift+K elsewhere) opens it.
"Classic view" remains a full-window escape hatch. `--snap` scenes `proto-*` in `src/main.rs`
cover each screen.

Screens 20 to 28 above are these scenes, copied from `target/snapshots/` (PNGs are not
committed):

```sh
for s in first-run:20-harness harness-key:21-harness-key agent-asks:22-agent-asks \
         agent-read:23-agent-read agent-report:24-agent-report agent-dig:25-agent-dig \
         agent-access:26-agent-access agent-terminal:27-agent-terminal agent-done:28-agent-done; do
  RUNE_SYSTEM_FONTS=off ./target/debug/discobox --demo --snap docs/design/onboarding/${s#*:}.png \
    --scene proto-${s%%:*} --settle
done
```
