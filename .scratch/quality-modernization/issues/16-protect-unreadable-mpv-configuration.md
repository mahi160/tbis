# 16: Protect unreadable mpv configuration

**What to build:** An existing file that cannot be read is not presented as a blank, editable configuration.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done ([gate](../evidence/20-phase2-gate.md): pass)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Distinguish missing from invalid encoding, permissions and I/O errors. Disable destructive autosave while the read is unresolved.

## Acceptance criteria

- [x] A missing file permits a new configuration; a valid one opens normally.
- [x] An unreadable file shows recovery guidance and is unchanged after leaving Settings.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

Blocker: 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

Traced: `mpv::user_config` turned every read error into an empty string, and Settings showed it as an editable file. Typing then overwrote the unread file, and clearing the text removed it.

Changed:

- `src/mpv/mod.rs`: `user_config` returns empty text only for a missing file; other errors, including invalid UTF-8, are returned.
- `src/settings.rs`: on an error, the mpv row shows the path, the cause, "The file is left unchanged" and how to recover, instead of the editor. No editor or change subscription exists, so neither the debounce, leaving Settings nor quitting writes the file. The error is logged.
- `src/components/settings.rs`: `SettingField::Note`, a row with no control.

Limits and open questions:

- The file is read when Settings opens; reopening Settings retries. A file that becomes unreadable while Settings is open is not re-checked before a save.
- What mpv does with an unreadable `mpv.conf` at playback is unchanged.
- Writing is unchanged: safe replacement is Ticket 17, and recovery of unsaved edits is Ticket 18.

Gate scenarios (nothing was compiled or run for this ticket, and no test was added):

1. Cargo batch.
2. No `mpv.conf`: the editor is empty and typing creates the file. A valid file opens with its text and saves edits.
3. An invalid-UTF-8 file, a file without read permission and a directory at that path: each shows the guidance with no editor. After leaving Settings and quitting, the file's bytes and permissions are unchanged.
4. Fix the file and reopen Settings: the editor shows it.
5. At 800 × 560, the guidance with its long path wraps inside the row, and searching Settings for "mpv" still finds it.
