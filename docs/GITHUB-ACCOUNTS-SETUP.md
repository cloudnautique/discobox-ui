# Setting up GitHub accounts (real app, real GitHub)

Settings ▸ Credentials has a **GitHub** section: your own GitHub App, the logins Discobox may
act as (a login is an `oauth` secret the computer refreshes by itself), and pasted tokens. Run the
app **without `--demo`**, against a computer you are happy to add `github-…` secrets to. Nothing
in this checklist has been run against real GitHub yet: where a screen differs, say so.

1. **Open it.** Sidebar ▸ Credentials (or Settings ▸ Credentials). Pick the computer in the
   selector at the top. You should see the **GitHub** heading, a boxed **Set up your GitHub app**
   card with three numbered steps (step 1 open), the buttons *Connect GitHub*, *Connect a bot
   login* and *Add a token* greyed out, and any GitHub secrets the computer already holds listed
   under **Accounts**.

2. **Step 1, create the app.** The app is **private** (`"public": false`): only its owner can install it, and the card says *Only <owner> can install it.* Tick **Let other accounts install it** to make it public. Because a private app can't be installed on another account, create it owned by the org whose repositories you want to reach (the card warns when your own private app and an org's logins don't fit). Leave **Owner** as your login to make the app under your own account, or type an org's name to make it under that org (you must be an owner; the browser opens `github.com/organizations/<org>/settings/apps/new`). Press **Create on GitHub**. The button text becomes “Waiting for
   you to finish creating the app in your browser…”. Your browser opens a page that says “Opening
   GitHub…” and then GitHub's *Register new GitHub App* page, already filled in: name
   `discobox-<this computer>` (it must be unique on GitHub; change it if it is taken), permissions
   *Contents*, *Pull requests*, *Issues*, *Administration* (creates repos) and *Workflows* (pushes
   to `.github/workflows`) = read and write, and *Metadata* = read-only, no webhook.
   Press **Create GitHub App**. The browser then says “Your GitHub app is created. You can close
   this tab…”. In the app, step 1 ticks and step 2 opens.

   **Already have an App, e.g. from another Mac or an earlier try, or one you built by hand? Use an
   existing App.** In the card press **Use an existing app** (under the Create button) and fill in
   the form. Nothing is assumed about the App:
   - **App address or slug**: its page (`https://github.com/apps/<slug>`), its settings page, or
     just the slug.
   - **Client ID**: on the App's settings page under *About*; it starts with `Iv1.` or `Iv23`.
   - **Owner**: *My account*, or an organisation and its login. An org settings address that names
     a different organisation than the one chosen is refused.
   - **Who can install it**: *Only the owner* (the default) or *Any account*. It is stored as the
     App's `public` flag and never guessed.
   Each field is checked as you type. **Add this app** then asks GitHub for a sign-in code, with no
   client secret:
   - GitHub knows it and Device Flow is on: the card goes to step 3 (*Install it*).
   - Device Flow is off: the card goes to step 2 with the usual instructions.
   - *Not found on GitHub. Check the address and the client ID.*: nothing is saved.
   The name shown is the slug. To build such an App by hand, see *Build the App yourself* below.

3. **Step 2, turn two things on in the GitHub App settings.** Press **Open the app's settings**
   (github.com/settings/apps/<name>). Under *Identifying and authorizing users*:
   - tick **Enable Device Flow**;
   - make sure **Expire user authorization tokens** is ticked (it is GitHub's default; without it
     GitHub sends no refresh token and Discobox refuses to save the login);

   then **Save changes**. Under *Install App* / *Advanced* the app is private (“Only on this
   account”) unless you ticked *Let other accounts install it*; the manifest sets that. Back in the app press
   **Check it**: it asks GitHub for a sign-in code. Success moves to step 3. If Device Flow is
   still off you see “Device Flow is off for this app. Tick ‘Enable Device Flow’…” under the card.

4. **Step 3, install it.** Press **Open the install page** and install the app on your own account
   and on each org whose repositories boxes should reach (an org owner must approve for org
   installs). Press **I've installed it**. The card closes and the app is a row under **GitHub apps**
   (name, owner, *Ready*), and the three Connect buttons are enabled.

   **Start over** at step 2 or 3 forgets the app on this desktop and returns to step 1; it never
   touches GitHub, so delete the app there too if it still exists. **Add another GitHub App**
   (under the list) makes a second app, for another org say. Leaving a half-made app: its row
   has **Continue setup**.

   **If an app was deleted on GitHub:** *Check it* (step 2) or a sign-in that gets a 404 finds out.
   A login that ended makes the desktop ask once in the background, but one 404 there only shows
   *May be gone from GitHub*; press **Check again** to ask on your say-so. Then the row says
   *Not found on GitHub* with **Check again**, **Set up again** and **Remove from Discobox**; its logins say *Needs a new app*.
   GitHub's docs name `incorrect_client_credentials` for the access-token request but not for the
   device-code one, so a 404, or an error of `incorrect_client_credentials` or `Not Found`, is
   taken as deleted and everything else (offline, Device Flow off, a 5xx) as temporary. To see it
   without GitHub, use `--demo`: it starts with your app and an `acme` app that is gone.

5. **Connect a login.** Press **Connect GitHub** (with more than one app that can sign in, it first
   asks **Which GitHub app?**). A box shows a code such as `WDJB-MJHT` and
   “Asking GitHub for a code…” then “The code works for 15 minutes.” Press **Open
   github.com/login/device**, type the code, and authorize. The box says “Waiting for you to
   approve on GitHub…” and then **Connected as `<your login>`**. Under **Accounts** a row appears:
   your login, *user login*, a chip per account the app is installed on, and the pill **Refreshes
   itself**. For a bot, press **Connect a bot login** and sign in to github.com *as the bot* (a
   private window, or sign out first) before approving; its row says *bot login*.

6. **Check it is kept, and use it.**
   - Close and reopen Settings ▸ Credentials: the rows are still there (they are read from the
     computer, not remembered by the app). `discobox secret ls` shows `github-<login>` (type
     `oauth`) and `github-bot-<login>` for a bot.
   - **Add a token** opens a form: paste a personal access token and say where it may be used
     (`acme` or `acme/web`). It is saved as `github-acme-web` and listed as *pasted token*, with
     *Details…* and *Rotate token…*. The pasted text is cleared from the field either way.
   - **Reconnect** on a row that says **Sign-in ended** (and the banner above the list) runs the
     same code flow and replaces that login.
   - Where GitHub access is asked for (a request in Needs you, and the manager's GitHub choice in
     the confirmation sheet) there is a **GitHub accounts…** link back to this page.

If something goes wrong: “GitHub sent no refresh token…” means *Expire user authorization tokens*
is off; “Device Flow is off…” means *Enable Device Flow* is off; “Couldn't save the login: … (HTTP
4xx)” means the computer refused the secret (its message is shown), which is worth a bug report
with that text. The apps are remembered in preferences as `githubApps` (client ID, slug, name,
stage, owner, whether GitHub still has it, and which logins came through it); an older single
`githubApp` is moved into the list the first time preferences are read. Each app records whether it is `public` (the one app older versions made is kept as public).

## Build the App yourself

Discobox makes its App from a manifest, but any GitHub App with the following works through
*Use an existing app*. On github.com: Settings ▸ Developer settings ▸ GitHub Apps ▸ *New GitHub
App* (or the same under an organisation's settings). The same lines are shown in the form.

- Device Flow is enabled (tick “Enable Device Flow”).
- “Expire user authorization tokens” is on.
- No webhook (untick “Active” under Webhook).
- Repository permissions: Contents, pull requests and issues (read and write), metadata (read-only).
- Only if Discobox should create repositories and forks: administration (read and write).
- The Client ID is at the top of the App’s settings page, under “About”.

Leave *Callback URL* empty (Device Flow needs none), choose *Only on this account* unless others
must install it, create the App, then install it where you work (*Install App* in its sidebar).
Never create or paste a client secret or a private key: Discobox asks for neither.
