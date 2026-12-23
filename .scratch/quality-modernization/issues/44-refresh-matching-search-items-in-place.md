# 44: Refresh matching search items in place

**What to build:** Fresh server metadata replaces stale local progress without moving cards.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md)

## Scope

Match by stable ID, keep initial order and append unseen IDs once. Preserve local-only items.

## Acceptance criteria

- [ ] A matching result gets the new watched state and playback position without changing its index.
- [ ] Duplicate server IDs do not create additional cards.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
