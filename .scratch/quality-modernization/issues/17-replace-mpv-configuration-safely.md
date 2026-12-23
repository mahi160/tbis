# 17: Replace mpv configuration safely

**What to build:** Saving a new configuration cannot truncate the last valid version on a failed write.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** blocked ([gate](../evidence/20-phase2-gate.md): hold; needs native Windows replacement evidence)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Use the established safe replacement pattern in the same directory. Preserve deliberate blank-to-reset behavior and handle platform differences.

## Acceptance criteria

- [ ] Failure before replacement leaves the original contents usable.
- [ ] A successful edit survives reopening; intentionally clearing still restores defaults.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

Blocker: 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

Traced: `save_user_config` used `std::fs::write`, which truncates `mpv.conf` before writing, so a failed or interrupted write lost the last valid version.

Changed, in `src/mpv/mod.rs` only:

- The text is written and synced to `mpv.tbis-tmp` beside the file, then renamed over it, as `config.rs` does. A leftover temporary file is removed by the next save.
- A symlinked `mpv.conf` stays a link; its target is replaced, with the temporary file beside the target.
- The existing file's permissions are carried over, and a file that cannot be opened for writing (read-only) is still refused.
- Blank text still removes `mpv.conf`. Ticket 16's handling of an unreadable file is unchanged.
- `save_user_config_to` takes the path, for gate tests.

Limits and open questions:

- The new file does not keep the old one's extended attributes, Windows ACL entries set on the file itself, or hard links.
- A dangling symlink is replaced by a regular file.
- The directory entry is not synced, as for `config.json`.
- A failed save is still only logged; keeping the edit is Ticket 18.

Gate scenarios (nothing was compiled or run for this ticket, and no test was added):

1. Cargo batch. Test `save_user_config_to` in a temporary folder: create, replace and reopen; blank text removes the file, including when it is already missing; a folder at the temporary path makes the save fail and leaves the original bytes.
2. A read-only `mpv.conf` is not replaced. On Unix, a 0600 file stays 0600 and a symlink stays a link with its target updated.
3. On macOS, Linux and Windows, edit in Settings twice, reopen Settings and check the text; clear it and check the file is gone. On Windows, also save while another program holds the file open: the save succeeds or the original stays whole.
