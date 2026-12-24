# 56: Keep the selected Library after discovery errors

**What to build:** A transient discovery error never silently switches a narrowed grid to All.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md)

## Scope

Keep the last confirmed selection and tabs on lookup failure. Preserve intentional fallback when successful discovery proves the Library is gone.

## Acceptance criteria

- [ ] Failure shows a recoverable error without displaying the wrong scope.
- [ ] A successful lookup removing the Library still returns to All; first-load failures remain recoverable.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

A failed Library lookup keeps the confirmed tabs and pick, loads that scope, shows the error with Retry and leaves the view stale (`after_lookup`). Behavior is for gate 59 to verify.
