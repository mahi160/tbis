# 46: Show Continue Watching without waiting for Home

**What to build:** Resume playback as soon as Continue Watching is usable even when other sections are slow.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done

**Blocked by:** [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md)

## Scope

Separate its load and failure state from the remaining batch in both layouts. Scope updates to the active refresh. Keep cross-row deduplication and refresh behavior.

## Acceptance criteria

- [ ] A fast Continue Watching response is actionable while an unrelated Library or Hero request is stalled.
- [ ] A failed or empty Continue Watching response does not hide other content; an old refresh cannot overwrite a new one.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

`src/home.rs`: Continue Watching is its own `Section` (data, loading, error, request). A new request or `mark_stale` drops the old task, so an old answer cannot land. A failed row keeps its data and shows its own Retry. Behavior is for gate 59 to verify.
