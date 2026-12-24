# 72: Offer a clickable return from PiP

**What to build:** The main-window placeholder provides an obvious Return to Player action alongside the shortcut.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md)

## Scope

Reuse the existing surface-return path and shared button. Do not enable browsing during PiP.

## Acceptance criteria

- [ ] Pointer and keyboard activation restore the video without restarting playback.
- [ ] The existing shortcut still works and no placeholder control remains after return.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

The PiP notice has a Return to Player button.

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
