# 74: Compute Watch Stats away from the UI

**What to build:** Opening Watch Stats does not stall navigation while a large watch history is decoded and aggregated.

**Phase:** 7 — Performance and resource usage  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md)

## Scope

Follow the Library background-work pattern for fetch, decode and aggregation. Publish only the completed summary or error.

## Acceptance criteria

- [ ] The same totals and dates are shown for a fixed history, including an empty history.
- [ ] Closing the page mid-request is safe and the foreground update does not scan all played items.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Fetch, decode and totals run on the background executor; closing the page drops the task.
