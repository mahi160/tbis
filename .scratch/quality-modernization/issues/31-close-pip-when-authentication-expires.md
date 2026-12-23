# 31: Close PiP when authentication expires

**What to build:** A server rejection during PiP returns to sign-in without an orphaned player window.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [24: Unify ordinary playback termination](24-unify-ordinary-playback-termination.md)

## Scope

Include session expiry in the playback teardown path. Preserve track and volume state, restore window appearance and avoid reentrant logout on a rejected report.

## Acceptance criteria

- [x] A 401 during PiP removes the secondary window and restores usable sign-in.
- [x] Normal close, fullscreen exit and subsequent playback still work.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/app.rs`, `src/player/mod.rs`).

- New `PlayerView::tear_down` (end the load, close PiP), used by normal close and by `session_expired`.
- `session_expired` still saves volume and tracks, exits fullscreen and restores the window background as before.
- No second sign-out: the teardown's reports are rejected too, but that session's expiry receiver takes one signal only, and the next sign-in gets a new channel.

Uncertainty: the queued Stopped (and watched or encoder release) goes out with the rejected token, so it only reaches the log as a failure. Sign-out from the menu is not reachable while the Player is open, so it was left alone.

Gate 34 scenarios, with a server that starts returning 401:

1. During PiP (a Progress report is rejected within 10 s): the PiP window closes, the main window shows sign-in with the server prefilled and the expiry message, and input works.
2. The same with a transcode, and near the end of an Episode: one sign-in screen, no repeated sign-out; signing in again stays signed in.
3. During fullscreen playback: fullscreen exits and the window is opaque again.
4. After signing in again: volume and tracks are kept; playback, PiP and normal close work.
