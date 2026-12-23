# 18: Keep unsaved mpv edits recoverable

**What to build:** The editor distinguishes saved changes from failed writes and lets the user retry.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done ([gate](../evidence/20-phase2-gate.md): pass)

**Blocked by:** [16: Protect unreadable mpv configuration](16-protect-unreadable-mpv-configuration.md), [17: Replace mpv configuration safely](17-replace-mpv-configuration-safely.md)

## Scope

Keep the latest pending text until acknowledged. Address debounce, leaving the page and quit without making promises after process exit.

## Acceptance criteria

- [x] Failed saves show a visible explanation and Retry; a subsequent successful retry clears the warning.
- [x] A late completion never clears newer edits; leaving with unsaved edits cannot silently discard them.

## Handoff

Tickets 16 and 17 are implemented, awaiting the gate. This slice preserves the unreadable-file guard for new editors, safe replacement and blank-to-reset.

- `src/settings.rs`: an app-owned draft keeps the editor and latest text alive while unsaved, even after Settings closes. The 500 ms debounce continues across navigation. It reads the current buffer, saves and acknowledges on the foreground thread in one update; no delayed write owns an older snapshot. Failure keeps the draft and sets an error. Retry writes the current text, and success clears the warning.
- `src/app.rs` and `src/main.rs`: the existing error banner and Retry appear above non-player content, including after leaving Settings. App quit/close shortcuts and native main-window close first try saving. On failure, **Keep App Open** retains the draft; only explicit **Quit Without Saving** discards it. PiP still handles its own Close Window action. Shutdown paths that cannot be intercepted get a best-effort flush; nothing is promised after process exit.
- `src/app/updates.rs`: an installed update does not automatically relaunch while the draft cannot be saved; the user can recover the edits and reopen manually. `src/components/dialog.rs` supplies the quit warning.

Gate scenarios for [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md):

1. With a disposable support directory, block replacement after opening a readable file (for example, use a directory at the expected temporary file path). Type, wait for debounce, and check the visible failure, original bytes and editable text. Edit again while the failure persists; remove the obstruction and Retry. Only the latest text should be on disk, and the warning should clear. Include rapid edits around the timer and a failed blank-to-reset followed by a successful retry.
2. Leave mid-debounce via Back and a tab switch, then repeat after the warning appears. Reopen Settings (including opening it a second time while already in Settings); verify the latest draft is recoverable and can be saved. Recheck Ticket 16 with an unreadable file and no draft: no editor and no write.
3. Exercise the app quit and close shortcuts plus the native main-window close control on each available platform. Confirm an immediate save on a writable file and a warning without closing on failure. Check keyboard dismissal, repeated quit attempts, successful recovery, and explicit quit without saving (original file unchanged). Check PiP Close Window still returns to the Player, and record any native termination paths that bypass the warning.
4. Inspect or simulate the updater's post-install path without a real install: a failed save leaves the app running and explains how to finish. The banner is not overlaid on active video; it remains available after returning to non-player content.

Source inspection only: no build, tests, lint or screenshots ran, and no test was added. The gate still needs compile and native focus/dialog evidence.
