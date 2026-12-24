# 57: Reset the Episode list on a season change

**What to build:** Switching seasons reveals the new season’s first Episode predictably.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md)

## Scope

Use the existing scroll handle and keep the selector accessible. Distinguish changing season from refreshing the same season.

## Acceptance criteria

- [ ] After deep scrolling a different season starts at its first Episode, including a short season.
- [ ] An ordinary refresh does not force a scroll reset; an older response cannot replace the selected season.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

`src/series.rs`: changing season scrolls back up to the season tabs when the page is past them. Refreshing the same season does not scroll. Behavior is for gate 59 to verify.
