# 83: Verify performance with comparable workloads

**What to build:** Quantify improvements and decide which optimizations warrant further work.

**Phase:** 7 — Performance and resource usage  
**Model:** V — Phase verifier, with native tester where required  
**Type:** Verification gate  
**Status:** hold

**Blocked by:**
- [74: Compute Watch Stats away from the UI](74-compute-watch-stats-away-from-the-ui.md)
- [75: Reconcile a season in one pass](75-reconcile-a-season-in-one-pass.md)
- [76: Share poster action data in the Library](76-share-poster-action-data-in-the-library.md)
- [77: Reuse the poster action pattern in Search and Home](77-reuse-the-poster-action-pattern-in-search-and-home.md)
- [78: Limit offscreen Episode rendering](78-limit-offscreen-episode-rendering.md)
- [79: Serialize ordinary preference writes](79-serialize-ordinary-preference-writes.md)
- [80: Measure Library metadata and search cost](80-measure-library-metadata-and-search-cost.md)
- [81: Measure poster memory and cache reuse](81-measure-poster-memory-and-cache-reuse.md)
- [82: Assess paging without weakening Search](82-assess-paging-without-weakening-search.md)

## Scope

Run the measurement recipes in 80 and 81, complete 82 with evidence and compare against 07 and 59. Exercise large histories, long seasons, pending toggles and bursts of settings writes.

## Acceptance criteria

- [ ] Report conditions, sample ranges, costs, trade-offs and unavailable metrics; distinguish foreground stalls from network latency.
- [ ] Prove ordered save, failure recovery, logout and quit under delayed I/O. Record a go, defer or no-go for paging and cache changes without implementing them.
- [ ] Record a pass or hold decision against every phase ticket, including unavailable native checks and the owner of each open risk.

## Verification protocol

Review the combined phase diff and the acceptance lists of all phase tickets. Add or complete the smallest behavior regressions that cover the changed risks, then run one integrated check batch per the [phase protocol](../PLAN.md#phase-protocol). Fix or return failures to their owner and rerun only the affected checks. Record commands, host, revision, results and unverified cases here. Do not mark the gate passed on missing required evidence.

## Evidence and decision

**HOLD.** Static checks pass; no live run or measurement. Accepted by the owner as an exception. [Evidence](../evidence/83-phase7-gate.md)
