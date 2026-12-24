# 78: Limit offscreen Episode rendering

**What to build:** A long season does not require constructing every Episode row for each redraw.

**Phase:** 7 — Performance and resource usage  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [57: Reset the Episode list on a season change](57-reset-the-episode-list-on-a-season-change.md), [66: Activate Episode rows without a pointer](66-activate-episode-rows-without-a-pointer.md), [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md)

## Scope

Confirm the layout cost first. Preserve variable content, the Series header, season selector, cast and focus. Avoid a nested scroll trap; escalate if layout cannot be preserved.

## Acceptance criteria

- [ ] For a long season the mounted work tracks visible rows rather than the entire list, with the first and last Episode reachable.
- [ ] Short seasons, keyboard actions, spoiler protection and season switching remain intact.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

`components/windowed.rs` builds only the rows in view, plus the keyboard's row, inside the page's own scroller. **Deviation:** the layout cost was not measured first; it follows from the code building every row and requesting every still. It assumes Episode rows share one height, which holds because the still is the tallest part.
