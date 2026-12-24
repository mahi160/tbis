# 63: Restore Library focus after resize or Back

**What to build:** The same Movie or Series remains the keyboard target across reflow and detail navigation.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [62: Move through the Library grid with arrows](62-move-through-the-library-grid-with-arrows.md)

## Scope

Use stable item identity instead of a stale row and column. Choose a nearby valid item when the original disappears.

## Acceptance criteria

- [ ] Resize and return from details keep the focused poster visible and actionable.
- [ ] Removing a focused item or emptying the Library does not trap focus or activate another item accidentally.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

The cursor holds the item id, with its old place as the fallback. A column change scrolls to it again; Back restores the focus handle saved when the page opened (`app.rs`).

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
