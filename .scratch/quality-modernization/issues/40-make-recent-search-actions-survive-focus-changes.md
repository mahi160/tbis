# 40: Make recent search actions survive focus changes

**What to build:** Recent searches can be picked or cleared reliably without racing input blur.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [35: Give visible content one navigation decision](35-give-visible-content-one-navigation-decision.md)

## Scope

Confirm mouse and keyboard event order; keep the search interaction alive while focus is inside its controls. Do not add arbitrary delays.

## Acceptance criteria

- [ ] A single Clear action removes history and stays cleared after reopening; selecting a row starts that search.
- [ ] Leaving Search still dismisses the empty recent list and does not flicker or double-activate.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
