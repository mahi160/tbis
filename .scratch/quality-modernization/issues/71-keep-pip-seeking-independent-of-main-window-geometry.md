# 71: Keep PiP seeking independent of main-window geometry

**What to build:** The same pointer fraction seeks to the same time regardless of which window laid out last.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done

**Blocked by:** [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md)

## Scope

Confirm simultaneous mounting and slider bounds. Mount only the active timeline or use independent widget state bound to one playback clock. Do not duplicate playback sessions.

## Acceptance criteria

- [ ] Seeking near 25% and 75% works after resizing both windows and moving playback between them.
- [ ] A drag commits one seek, with no jumps following a PiP transition.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

The main window drops its timeline while in PiP, so one slider is mounted; a drag under way is cancelled on either transition.

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
