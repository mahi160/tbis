# 60: Make the Settings sidebar keyboard accessible

**What to build:** Every settings section can be reached, identified and selected without a pointer.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md)

## Scope

Use the shared button or an existing focusable selector, preserving selected styling and normal search-field editing.

## Acceptance criteria

- [ ] Keyboard activation changes sections and visibly distinguishes focus from selection.
- [ ] Mouse selection and Settings filtering still work; focus does not get trapped.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Sidebar rows are Tab stops with a ring (`list::tab_stop`); selection keeps its fill.

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
