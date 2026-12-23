# 69: Reveal full card titles on hover and focus

**What to build:** Long titles and remakes can be distinguished without leaving the grid.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [61: Make a poster usable without hover](61-make-a-poster-usable-without-hover.md), [64: Give Continue Watching and Next Up keyboard actions](64-give-continue-watching-and-next-up-keyboard-actions.md)

## Scope

Reuse existing tooltip or focus presentation and the available year or Episode context. Avoid reflow or a second line on every card.

## Acceptance criteria

- [ ] Long poster and wide-card captions can be read completely with mouse and keyboard.
- [ ] Short titles stay uncluttered and no additional navigation stop is introduced.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Cut-off captions show in full in a tooltip on hover and over the art on keyboard focus.

Not yet tried in the running app; see the Phase 6 gate (ticket 73).
