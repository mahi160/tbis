# 36: Align the title bar with visible content

**What to build:** Selected tabs consistently reflect the visible destination.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [35: Give visible content one navigation decision](35-give-visible-content-one-navigation-decision.md)

## Scope

Use the shared decision instead of classifying entity types or duplicating search visibility. Keep Movie and Series details associated with their originating tab.

## Acceptance criteria

- [ ] Search, Settings and Watch Stats do not highlight an unrelated tab.
- [ ] Returning from those screens restores the correct selection.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
