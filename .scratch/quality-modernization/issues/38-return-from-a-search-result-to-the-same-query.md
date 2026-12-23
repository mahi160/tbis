# 38: Return from a search result to the same query

**What to build:** Opening a result and going Back restores the search instead of erasing it.

**Phase:** 4 — Navigation and Search  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [37: Dismiss the visible search before hidden details](37-dismiss-the-visible-search-before-hidden-details.md)

## Scope

Keep the result origin when pushing a detail. Distinguish a suspended search from a visible one. Preserve explicit tab-switch dismissal.

## Acceptance criteria

- [ ] Movie and Series results open above Search and return to the same query and results, including nested details.
- [ ] Direct Play and close return to the search; an explicit tab switch does not revive it unexpectedly.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
