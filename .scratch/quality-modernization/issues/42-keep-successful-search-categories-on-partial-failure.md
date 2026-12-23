# 42: Keep successful search categories on partial failure

**What to build:** A failed Episode request cannot hide successful Movies or Series.

**Phase:** 4 — Navigation and Search  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md)

## Scope

Accept each category independently, preserve local matches and keep cancellation tied to the active query.

## Acceptance criteria

- [ ] One failure leaves successful and local results usable with an explanation for the affected category.
- [ ] All failures remain distinct from no matches; stale responses cannot populate a newer query.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
