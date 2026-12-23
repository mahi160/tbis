# 70: Keep player shortcuts out of focused controls

**What to build:** Space and Enter perform the focused control’s action rather than unrelated transport actions.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md)

## Scope

Establish actual GPUI dispatch order first. Scope conflicting shortcuts to the player surface; preserve native menu and slider handling. If already correct, record evidence instead of patching.

## Acceptance criteria

- [ ] Quality and Audio controls activate without toggling playback or playing the next Episode, including while Up Next is visible.
- [ ] Surface shortcuts still work after closing a menu, and Escape behavior remains predictable.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
