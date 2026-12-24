# 66: Activate Episode rows without a pointer

**What to build:** Episode rows in Series and Search have keyboard equivalents for their existing actions.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md)

## Scope

Use canonical interactive controls. Preserve separate play, open and toggle semantics where present.

## Acceptance criteria

- [ ] Search Episodes open the correct detail; Series Episodes expose their existing actions with visible focus.
- [ ] Nested controls do not also activate the row, and text fields keep their editing keys.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Series and Search Episode lists are one Tab stop each. On Series, the current row's watched toggle is the next stop.

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
