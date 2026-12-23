# 37: Dismiss the visible search before hidden details

**What to build:** Back removes only the topmost visible destination.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [35: Give visible content one navigation decision](35-give-visible-content-one-navigation-decision.md)

## Scope

Use the shared content precedence and preserve text-input editing shortcuts. Cancel obsolete navigation lookups when dismissing their origin.

## Acceptance criteria

- [ ] Back from Search over a detail exposes the same underlying detail, not the tab behind it.
- [ ] A second Back returns to the prior destination. Tab root Back is harmless.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
