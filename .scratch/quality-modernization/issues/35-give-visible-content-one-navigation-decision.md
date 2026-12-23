# 35: Give visible content one navigation decision

**What to build:** Rendering has a single explicit answer for the topmost visible destination.

**Phase:** 4 — Navigation and Search  
**Model:** L — Large reasoning model required  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md)

## Scope

Start with player, search, detail and tab precedence. Give off-tab details explicit identity at creation. Keep existing entities and subscriptions; no generic router or wholesale stack rewrite.

## Acceptance criteria

- [ ] The same visible screen appears for login, each tab, details, Settings, Watch Stats, Search and Player as before this migration.
- [ ] Callers can distinguish an underlying tab from an off-tab destination without inspecting runtime entity types.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
