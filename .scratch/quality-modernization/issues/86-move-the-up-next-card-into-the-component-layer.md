# 86: Move the Up Next card into the component layer

**What to build:** Up Next looks and behaves the same while the player no longer builds its card inline.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md)

## Scope

Move only the visual composition. The player still chooses the Episode, countdown, cancellation and Play now actions. Use shared buttons and tokens.

## Acceptance criteria

- [ ] The card shows the correct Episode and countdown with both existing actions.
- [ ] No second timer, new state or duplicate layout remains in the player.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

`components::video::up_next_card` draws it; the Player supplies the title, the countdown and both callbacks.
