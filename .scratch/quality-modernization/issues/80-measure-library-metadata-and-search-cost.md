# 80: Measure Library metadata and search cost

**What to build:** Determine whether full Library loading is an actual bottleneck for small and large servers.

**Phase:** 7 — Performance and resource usage  
**Model:** S — Luna / Haiku  
**Type:** Investigation only  
**Status:** ready-for-agent

**Blocked by:** [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md)

## Scope

Prepare a measurement protocol in this ticket for payload bytes, item count, decode time, index cost, refresh and local search latency. The phase verifier runs it; no production instrumentation.

## Acceptance criteria

- [ ] Describe repeatable cold and warm cases with the same server, sort, scope and host; record no private titles or URLs.
- [ ] Specify how to separate network time, decoding and retained data. Mark inaccessible datasets rather than inventing values.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md) owns execution and any measurements.

## Findings

Pending investigation.
