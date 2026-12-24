# 87: Centralize playback error presentation

**What to build:** Playback failures retain consistent actions and appearance without inline action layouts in the player.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md)

## Scope

Reuse the existing error panel and shared buttons. The feature decides whether Retry is available and supplies callbacks.

## Acceptance criteria

- [ ] Recoverable errors offer Retry and Go back; fatal renderer failures offer only the supported action.
- [ ] The error remains readable over video in every theme and no playback policy moves into the component.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

`components::video::playback_error` draws it, with Retry only when the Player passes one. The Picture-in-Picture notice moved the same way (`pip_notice`).
