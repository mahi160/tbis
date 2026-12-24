# 55: Commit Library sorting with its results

**What to build:** The selected sort, saved preference and displayed items describe the same successful ordering.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done

**Blocked by:** [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md)

## Scope

Distinguish pending from committed order, following the existing shown-vs-picked Library pattern. Show inline progress while retaining usable rows.

## Acceptance criteria

- [ ] On failure the prior ordering and persisted choice agree; Retry requests the intended order.
- [ ] Rapid changes commit only the newest successful active request, with a clear loading cue.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

`src/library.rs`: `sort` stays the committed, saved order; `requested` is the pending one. The menu reads "Sorting by …" while it loads. A failed choice stays requested, so Retry, and also a later automatic reload, asks for it again. Behavior is for gate 59 to verify.
