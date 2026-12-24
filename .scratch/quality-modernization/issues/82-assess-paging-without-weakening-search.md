# 82: Assess paging without weakening Search

**What to build:** Define when paging would improve the Library while preserving search and browsing behavior.

**Phase:** 7 — Performance and resource usage  
**Model:** M — Sonnet or equivalent  
**Type:** Investigation only  
**Status:** implemented, awaiting gate

**Blocked by:** [80: Measure Library metadata and search cost](80-measure-library-metadata-and-search-cost.md)

## Scope

Record a decision brief in this ticket; the verifier supplies measurements before final recommendation. Compare lightweight summaries, current loading and server paging. Do not implement paging.

## Acceptance criteria

- [ ] Explain implications for total counts, stable sorting, local matches, per-Library tabs, refresh and restored focus.
- [ ] State a decision rule, risks and smallest future experiment; defer a verdict if data is missing.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md) owns execution and any measurements.

## Findings

Decision brief. **Verdict deferred** until ticket 83 supplies ticket 80's measurements. No paging was implemented.

| Concern | Full load (today) | Smaller payload, full load | Server paging |
| --- | --- | --- | --- |
| Total count | List length | Same | Needs the server's total record count |
| Stable sorting | One snapshot | Same | Pages can skip or repeat items as the server changes; needs a unique tie-break |
| Local matches | All names | Same | Only loaded pages, unless names are fetched separately |
| Library tabs | One list per load | Same | Page state per tab, sort and grouping |
| Refresh | Replaces the list | Same | Must reload the visible window and keep position |
| Restored focus | Cursor finds the item id | Same | The item's page must be loaded first, or focus falls back |

**Decision rule (proposed):** keep the full load unless, on the largest real library, a warm visit takes over 1 s to show posters on the local network, decode plus index takes over 100 ms, or local matching takes over 16 ms per keystroke. If one is exceeded, first trim the payload, which keeps every behavior above. Page only if that is not enough.

**Risks:** the thresholds are judgment, not measurement. A remote server makes network time dominate, which trimming helps less.

**Smallest future experiment:** `curl` one 200-item page with a total record count against the full request, same sort, and compare time and size.
