# 43: Retry only a failed search category

**What to build:** A user can recover missing results without retyping or disturbing successful sections.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [42: Keep successful search categories on partial failure](42-keep-successful-search-categories-on-partial-failure.md)

## Scope

Reuse the existing category request and query cancellation rules. Keep retry actions local to failed sections.

## Acceptance criteria

- [ ] Retry refreshes only the failed category, preserves visible successes and cannot run twice concurrently.
- [ ] Changing the query while retrying cannot reinsert the old category.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
