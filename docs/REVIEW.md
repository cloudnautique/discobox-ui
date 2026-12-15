# Rules reviewers hold the code to

- **A tag value never puts a box in the ledger.** The desktop's id is not a secret (the app writes it in clear on the boxes it tags), and any agent that can list the project's boxes can copy it. A box with the `onboarding`, `signin` or `harness-check` tag, with any value, is only ever offered to the person as a question. Only a create the server answered to this desktop is recorded (`Cx::record_made`), and only a box the ledger holds, for that purpose, is removed without asking (`boxes::destroy::authorise`).
- **A pref never grants authority either.** `onboarding_box` helps find the box after a restart; it does not let the box be archived.
- **Archive and purge are built in `src/api/destroy.rs` only**, and sent only from `src/features/boxes/destroy.rs`, with a sheet's confirmation or a ledger-backed `Authorised`.
