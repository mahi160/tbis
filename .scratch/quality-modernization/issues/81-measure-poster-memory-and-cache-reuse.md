# 81: Measure poster memory and cache reuse

**What to build:** Distinguish retained image memory from repeated downloads or decoding during browsing.

**Phase:** 7 — Performance and resource usage  
**Model:** S — Luna / Haiku  
**Type:** Investigation only  
**Status:** implemented, awaiting gate

**Blocked by:** [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md)

## Scope

Prepare a phase measurement recipe for first grid, deep scroll, reverse scroll, tab switch and return. Keep all cache limits unchanged.

## Acceptance criteria

- [ ] Capture points distinguish process memory, available GPU data, image fetches and recovery, with a fixed viewport and item count.
- [ ] Document what evidence would justify a cache change and what would indicate harmful churn.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md) owns execution and any measurements.

## Findings

Protocol for ticket 83. Cache limits are unchanged and nothing has been measured.

**Code facts:** posters are requested at `fillWidth=400`, so one decodes to about 400 × 600 × 4 = 0.96 MB (computed; the `POSTERS_KEPT` comment says 0.6 MB). A Library grid keeps 200, Home and Search 120 each. The cache is element state, so by the code a page that stops being drawn frees its images and fetches them again on return.

**Fixed conditions:** 1200 × 800 window, default theme, one Library of known size (at least 400 items, else report the smaller one), fresh launch, app pointed at the logging proxy.

**Capture points:** (1) first grid settled, (2) after scrolling to item 400, (3) back at the top, (4) on another tab, (5) back on the Library.

At each: `footprint <pid>` (includes GPU allocations on Apple silicon; mark unavailable elsewhere), the count of `/Images/` requests and of repeated URLs since the last point, and from a screen recording the time until no placeholder remains.

**Would justify a change:** footprint that does not fall on (4), or return visits (3, 5) that take visibly long while their images could have stayed within a modest bound.

**Harmful churn:** the same URL fetched twice inside one screen of scrolling, placeholders flashing on small back-and-forth scrolls, or one frame drawing more images than the bound.
