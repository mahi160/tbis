# 54: Suspend the Hero when not visible

**What to build:** Home does not rotate featured content in the background.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [52: Provide a persistent Hero pause control](52-provide-a-persistent-hero-pause-control.md)

## Scope

Tie recurring work to actual Home visibility and window activity. Preserve manual pause and the chosen slide; avoid competing timers.

## Acceptance criteria

- [ ] Switching to a detail, tab, Search or Player, or deactivating the window, suspends advancement.
- [ ] Returning resumes a single full interval only when allowed; elapsed time does not cause a catch-up jump.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

`AppView::render` tells Home whether it is the page on screen; a window-activation observer drops the wait, which restarts in full on return. Behavior is for gate 59 to verify.
