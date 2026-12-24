# 80: Measure Library metadata and search cost

**What to build:** Determine whether full Library loading is an actual bottleneck for small and large servers.

**Phase:** 7 — Performance and resource usage  
**Model:** S — Luna / Haiku  
**Type:** Investigation only  
**Status:** implemented, awaiting gate

**Blocked by:** [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md)

## Scope

Prepare a measurement protocol in this ticket for payload bytes, item count, decode time, index cost, refresh and local search latency. The phase verifier runs it; no production instrumentation.

## Acceptance criteria

- [ ] Describe repeatable cold and warm cases with the same server, sort, scope and host; record no private titles or URLs.
- [ ] Specify how to separate network time, decoding and retained data. Mark inaccessible datasets rather than inventing values.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md) owns execution and any measurements.

## Findings

Protocol for ticket 83. Nothing here has been measured.

**Code facts:** the grid loads every item of a kind in one request (`Fields=ProductionYear`, poster tags, user data). Fetch, decode and the lowercased name index run off the UI thread. Local Search matching runs on the UI thread on every keystroke. A tab visit reloads data older than 60 s.

**Conditions to record:** host, revision, release build, server version, wired or Wi-Fi, sort, scope (merged or one Library) and item count. No titles, URLs or tokens.

| Cost | How |
| --- | --- |
| Payload bytes, network time | `curl` the query `items_with` builds, body to a temp file, 10 runs: size and total time |
| Decode and index | A temporary ignored release test that decodes the saved body and lowercases the names; do not commit it |
| Retained data | Process footprint before and after the first tab visit, images excluded by measuring at an empty viewport or subtracting ticket 81's figure |
| Refresh | Screen recording: tab click to first poster frame |
| Local search | Same ignored test: match a needle that hits nothing, over the name list |

**Cold** is the first tab visit after launch. **Warm** is a revisit more than 60 s later. The server's own cache cannot be reset from a client, so say so.

**Datasets:** each real library that exists, recorded by count. 10,000 and 50,000 items may be made by repeating a real response, for decode and search only. Mark them synthetic. A network figure for a size that does not exist is "unavailable".
