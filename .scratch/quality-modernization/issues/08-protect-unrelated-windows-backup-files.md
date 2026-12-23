# 08: Protect unrelated Windows backup files

**What to build:** Launching a portable copy cannot remove backups it did not create.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** blocked ([gate](../evidence/20-phase2-gate.md): hold; needs native Windows swap and cleanup evidence)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Trace startup cleanup and swap rollback. Require updater ownership evidence rather than matching a suffix or prefix; preserve unknown legacy leftovers.

## Acceptance criteria

- [ ] Unrelated DLL backups and staging-like directories survive startup, including on a first launch.
- [ ] A completed update can still clean its own leftovers; a recoverable interrupted update retains its backup.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation handoff

Blocker: 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

Changed, in `src/update/bundle.rs` (only Windows calls it: `platform/windows` startup cleanup and `Installed::install`):

- Backups are now `<name>.tbis-update-<uuid>.old`. A swap no longer deletes an existing `<name>.old`.
- A fully successful swap writes `swap-complete` into its staging folder and keeps the folder. A failed swap still removes its own staging folder.
- Startup cleanup deletes only marked staging folders and managed-name backups carrying that folder's name. Backups go first; the folder stays for a retry if any remain.

Preserved on purpose, never auto-deleted:

- Legacy `<name>.old` files and unmarked `.tbis-update-*` folders. The update *to* this version is installed by the old updater, so existing installs keep that one set of `.old` files (including `libmpv-2.dll.old`).
- Backups and staging folders of interrupted updates or incomplete rollbacks, and of a swap whose marker could not be written. Recovery is manual: rename the backup back.

Gate scenarios (nothing was compiled or run for this ticket):

1. Cargo batch. Two tests in `bundle.rs` were updated for the new names; the success test also covers an unrelated `other.dll.old` and `.tbis-update-mine/`.
2. First launch of a portable copy with unrelated `*.dll.old`, `tbis.exe.old` and `.tbis-update-*` items: all survive.
3. Native Windows update from a build containing this change: relaunch starts the new `tbis.exe`, running exe and loaded DLLs rename to the longer names, and cleanup removes this update's backups and folder once the old process exits.
4. Interrupt a swap (unmarked folder with backups): startup keeps both; a later successful update leaves them untouched.
5. A locked backup keeps the marked folder; a later launch finishes cleanup.

Uncertainty: `platform/windows/update.rs` says the running exe reports its renamed-aside name after a swap. `relaunch` depends only on the parent folder there, but `installed()` requires the file name `tbis.exe`, so scenario 3 must confirm relaunch. This predates the change.
