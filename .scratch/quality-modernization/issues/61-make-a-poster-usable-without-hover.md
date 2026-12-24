# 61: Make a poster usable without hover

**What to build:** Keyboard focus reveals the same primary and secondary actions as the pointer on a poster.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md)

## Scope

Establish one card interaction contract using existing design and button primitives. Avoid adding a Tab stop for every poster or nesting conflicting activation handlers.

## Acceptance criteria

- [ ] Open and Play are discoverable and independently reachable; activating Play does not also open details.
- [ ] Hover and focus have equivalent cues, and the card returns to its resting appearance when both leave.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
