# 39: Restore the search scroll anchor

**What to build:** Returning from a result reveals the same area of a long result set.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [38: Return from a search result to the same query](38-return-from-a-search-result-to-the-same-query.md)

## Scope

Keep a scroll anchor for the active query. Avoid retaining old positions after a new query or account change.

## Acceptance criteria

- [ ] Opening a late result and returning keeps that result visible without scrolling from the top.
- [ ] A new query starts at the beginning and a shorter list clamps safely.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
