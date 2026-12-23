# 11: Prevent stale instances from restoring a session

**What to build:** Closing an older instance cannot undo logout or replace a newer account’s session.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** L — Large reasoning model required  
**Type:** Implementation  
**Status:** blocked ([gate](../evidence/20-phase2-gate.md): hold; needs native Windows and installed-update relaunch evidence)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Choose the smallest supported ownership policy after tracing launch, relaunch, quit and persistence. Cover contention over temporary writes. Escalate if new OS dependencies are needed.

## Acceptance criteria

- [ ] Two launches followed by logout and stale quit leave the app signed out on restart, or the second writer is prevented.
- [ ] A crashed instance does not permanently block launch; update relaunch still works. No token is printed.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation handoff

Blocker: 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

Policy: one running instance per data folder, so there is never a second writer. No new dependency (`std::fs::File::try_lock`, Rust 1.89+).

Traced: `main` loads the config once and the app saves the whole of it from memory on sign-in, sort, recent searches, settings, player close, quit and logout, all on the UI thread, through the fixed `config.json.tmp`. A second instance therefore held a stale session, and two writers could collide on the temporary file. Relaunch: macOS waits for the old process to exit before `open`; Windows spawns the new process before the old one quits.

Changed:

- `src/support_dir.rs`: `claim` takes an exclusive OS lock on `instance.lock` in the data folder, retrying for up to 5 s. The OS drops it on exit or crash; the file stays.
- `src/main.rs`: claims before `platform::init` and the config load, and holds it until exit. A refused launch logs `tbis is already running` and returns, touching neither the config nor the running instance's log or update files. The Windows `--self-test` skips the claim.
- `docs/windows.md`: notes the single instance.
- Temporary writes keep the fixed name: one process writes, on one thread, and the next save still removes a leftover that may hold a token.

Limits and open questions:

- A refused launch shows nothing and does not focus the running window (macOS normally activates it from Finder or the Dock). Focusing it needs inter-process messaging; the owner decides whether that is wanted. On Windows the refusal is not logged, because `tbis.log` is not yet attached.
- A hung, not crashed, instance blocks launch until it is ended. A Windows update relaunch gives up if the old process takes more than 5 s to exit.
- If locking itself fails (a filesystem without locks), the app logs it and runs unprotected, as before.
- Builds older than this take no lock, so one running beside a new build can still overwrite its config.
- Development: all `cargo run` builds share `tbis-dev`. Quit the old one before launching a rebuild, or the new one exits and the old window is what gets screenshotted.

Gate scenarios (nothing was compiled or run for this ticket, and no test was added):

1. Cargo batch. Add `support_dir.rs` tests for `claim_at` with a temporary folder and zero wait: a second claim returns `None` while the first file is open and succeeds after it is dropped; a claim with a wait succeeds when the first is released during it.
2. Launch, then launch the same build again (macOS: run the binary directly or `open -n`; Windows: double-click): the second exits after about 5 s, and the first's session, config and log are unaffected. Log out and quit the first; restart is signed out.
3. Kill the app during use, then relaunch: it starts.
4. Installed update on macOS and Windows: the new version relaunches.
5. Quit and reopen immediately: it starts.
6. Windows packaged `--self-test` passes while the installed app is open.
7. No log line from these scenarios contains a token.
