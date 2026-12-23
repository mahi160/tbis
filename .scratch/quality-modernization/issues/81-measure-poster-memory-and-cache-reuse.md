# 81: Measure poster memory and cache reuse

**What to build:** Distinguish retained image memory from repeated downloads or decoding during browsing.

**Phase:** 7 — Performance and resource usage  
**Model:** S — Luna / Haiku  
**Type:** Investigation only  
**Status:** ready-for-agent

**Blocked by:** [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md)

## Scope

Prepare a phase measurement recipe for first grid, deep scroll, reverse scroll, tab switch and return. Keep all cache limits unchanged.

## Acceptance criteria

- [ ] Capture points distinguish process memory, available GPU data, image fetches and recovery, with a fixed viewport and item count.
- [ ] Document what evidence would justify a cache change and what would indicate harmful churn.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md) owns execution and any measurements.

## Findings

Pending investigation.
