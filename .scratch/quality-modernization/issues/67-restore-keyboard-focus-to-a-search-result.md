# 67: Restore keyboard focus to a Search result

**What to build:** Search users can move from the field into results, open an item and return to it.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [38: Return from a search result to the same query](38-return-from-a-search-result-to-the-same-query.md), [61: Make a poster usable without hover](61-make-a-poster-usable-without-hover.md)

## Scope

Use result identity and the restored query. Do not steal input focus when the server responds or create hundreds of tab stops.

## Acceptance criteria

- [ ] A user can reach Movies, Series and Episodes from the field and return to editing.
- [ ] Back restores the last result where present; a changed result set uses a predictable fallback.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Tab goes from the field into the first results; Up from the top returns to it. Each section remembers its result until the query changes.

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
