# 97: Assess optimistic mutation simplification

**What to build:** Decide whether a smaller mutation model can preserve watched and favorite behavior.

**Phase:** 9 — Product verification and deferred decisions  
**Model:** M — Sonnet or equivalent  
**Type:** Investigation only  
**Status:** done

**Blocked by:** [75: Reconcile a season in one pass](75-reconcile-a-season-in-one-pass.md), [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md)

## Scope

Trace rapid toggles, refresh while pending, a failed latest request, cross-field independence and Next Up invalidation. Record the decision here, not in production code.

## Acceptance criteria

- [ ] Compare the current design against confirmed and desired state with in-flight ownership; show where a simpler model would lose information.
- [ ] Recommend retain or a narrow future migration with observable invariants and missing evidence. Do not rewrite mutation code.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [99: Decide release readiness across supported platforms](99-decide-release-readiness-across-supported-platforms.md) owns execution and any measurements.

## Findings

Read from `src/detail.rs`, `series.rs` and `movie.rs`; nothing was run beyond the existing tests.

| Case | Current design | Confirmed + desired + in-flight |
| --- | --- | --- |
| Rapid toggles | Sends every one, in order | Coalesces; same end state, since the server resets the resume position both ways |
| Refresh while pending | Keeps the pending field | Same |
| Refresh started before a toggle, answered after it settled | Kept, by `refresh_versions` | **Lost** unless it keeps a per-field counter too |
| Latest request fails | Re-reads the item, else last confirmed | Same |
| Watched and favorite | Independent keys | Independent entries |
| Next Up | `watched_revision` and pending count | Still needs both |

**Recommendation: retain.** The simpler model would still need the counters, so it mainly saves the extra requests.

**Invariants to keep:** one item's requests leave in click order; a failure rolls back only its own field; no older response overwrites a newer choice.

**Unverified risks, both from the per-view queue:** leaving a page with a request in flight and toggling the same item on another page can send the two out of order; a whole-series toggle and an Episode toggle are not ordered against each other.
