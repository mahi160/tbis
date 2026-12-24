# 76: Share poster action data in the Library

**What to build:** Opening and playing a Library poster no longer require separate deep copies of its metadata for each render.

**Phase:** 7 — Performance and resource usage  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md)

## Scope

Use the smallest safe ownership change at the Library callback boundary. Do not change the global Item model.

## Acceptance criteria

- [ ] Rendering a poster avoids duplicate full captures while activation still resolves the intended item.
- [ ] Reordering or replacing results cannot redirect Play to a different item.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Library items are `Rc<Item>`; card callbacks share the item itself, so a reorder cannot retarget them.
