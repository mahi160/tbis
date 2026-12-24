# 50: Retry a failed Home section in place

**What to build:** A failed primary or Library row can recover without resetting its neighbors.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [47: Publish Next Up independently](47-publish-next-up-independently.md), [48: Keep the default Movies and Series rows independent](48-keep-the-default-movies-and-series-rows-independent.md), [49: Show successful Modern Library rows progressively](49-show-successful-modern-library-rows-progressively.md)

## Scope

Use the existing error and retry components. Target only the failed request, including discovery when appropriate. Preserve populated sections on refresh.

## Acceptance criteria

- [ ] A row retry leaves successful rows, selection and horizontal positions intact.
- [ ] A repeated failure remains actionable without stacking requests; an empty success removes the error.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

Retry targets only the failed request and is ignored while that request runs. In the Modern layout a failed Movies or Series list shows under a "Featured" heading, since those lists only feed the hero. Behavior is for gate 59 to verify.
