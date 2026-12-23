# 61: Make a poster usable without hover

**What to build:** Keyboard focus reveals the same primary and secondary actions as the pointer on a poster.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done

**Blocked by:** [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md)

## Scope

Establish one card interaction contract using existing design and button primitives. Avoid adding a Tab stop for every poster or nesting conflicting activation handlers.

## Acceptance criteria

- [ ] Open and Play are discoverable and independently reachable; activating Play does not also open details.
- [ ] Hover and focus have equivalent cues, and the card returns to its resting appearance when both leave.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

A grid, row or result section is one Tab stop (`components/browse.rs`). The keyboard's card shows the play button, a highlighted title and a ring. Enter opens, Space plays.

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
