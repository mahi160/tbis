# 41: Indicate pending server results alongside local matches

**What to build:** Local matches appear immediately without suggesting the search has finished.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md)

## Scope

Use restrained existing status UI. Keep the debounce, minimum length and empty-state rules.

## Acceptance criteria

- [ ] A pending indicator remains discoverable with local results and no full-page spinner obscures them.
- [ ] It clears on completion, cancellation and short queries without briefly showing No matches.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
