# 64: Give Continue Watching and Next Up keyboard actions

**What to build:** Wide cards support playback and details without guessing an invisible click region.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [61: Make a poster usable without hover](61-make-a-poster-usable-without-hover.md)

## Scope

Preserve the wide card’s artwork-to-play and caption-to-open semantics. Use visible action cues and the poster focus conventions.

## Acceptance criteria

- [ ] A keyboard user can distinguish and invoke Resume or Play versus opening details.
- [ ] Progress and watched indicators remain legible and a single activation triggers only one action.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Same contract on wide cards: Enter opens details, Space resumes or plays.

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
