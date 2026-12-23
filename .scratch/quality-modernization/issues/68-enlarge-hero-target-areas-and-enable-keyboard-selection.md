# 68: Enlarge Hero target areas and enable keyboard selection

**What to build:** Small indicators remain visually subtle but can be selected reliably.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [52: Provide a persistent Hero pause control](52-provide-a-persistent-hero-pause-control.md), [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md)

## Scope

Use existing spacing and control tokens for at least 24 by 24 logical pixels per target. Preserve the active progress cue and identify each slide by title.

## Acceptance criteria

- [ ] Indicators have non-overlapping hit areas, visible focus and a distinguishable selected state.
- [ ] Selecting by keyboard or pointer changes exactly one slide and respects manual pause.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Each dot is a 24 px target and Tab stop, named after its slide.

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
