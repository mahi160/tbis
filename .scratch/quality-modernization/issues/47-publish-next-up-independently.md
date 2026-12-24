# 47: Publish Next Up independently

**What to build:** Next Up can appear without waiting for unrelated Home sections.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [46: Show Continue Watching without waiting for Home](46-show-continue-watching-without-waiting-for-home.md)

## Scope

Follow the Continue Watching pattern; reconcile identifiers when either row changes. Preserve server order and the row limit.

## Acceptance criteria

- [ ] Neither response order leaves the same Episode in both rows.
- [ ] A failed Continue Watching request does not suppress successful Next Up results.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

Next Up is its own section. Continue Watching's items are left out when the row is drawn (`not_resumed`), so response order does not matter. While Continue Watching is still loading, Next Up can briefly show an item that then moves. Behavior is for gate 59 to verify.
