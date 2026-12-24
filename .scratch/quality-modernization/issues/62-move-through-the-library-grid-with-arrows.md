# 62: Move through the Library grid with arrows

**What to build:** A keyboard user can browse visible and virtualized posters with one logical grid entry point.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done

**Blocked by:** [61: Make a poster usable without hover](61-make-a-poster-usable-without-hover.md)

## Scope

Use item identity and current column count. Reveal offscreen rows when moving, and do not consume arrow keys in inputs or menus.

## Acceptance criteria

- [ ] All four directions work at row boundaries and the incomplete last row; a long Library can be traversed beyond the mounted rows.
- [ ] Tab leaves the grid without visiting each poster; activation targets the visibly focused item.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Arrows use `browse::step` (unit tested: reading order, short last row). The grid scrolls to the item, including unmounted rows.

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
