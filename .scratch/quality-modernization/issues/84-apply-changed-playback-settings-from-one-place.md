# 84: Apply changed playback settings from one place

**What to build:** Changing seek steps, spoilers or automatic skipping reliably updates the running app and the next launch.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [79: Serialize ordinary preference writes](79-serialize-ordinary-preference-writes.md), [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md)

## Scope

Use one typed preference snapshot for these live effects. Keep persistence separate and avoid a generic settings framework.

## Acceptance criteria

- [ ] Each preference change takes effect once; unrelated changes do not reset current playback choices.
- [ ] Reset and restart agree with the displayed values, and device or account data outside Settings is preserved.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

`AppView::apply_settings` is the one place: it writes the config, publishes only the globals that changed (`Settings::set_globals`, also used at startup) and saves. Opening Settings now drops any older Settings page from history, which held stale values and would have written them back.
