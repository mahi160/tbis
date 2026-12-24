# 97: Assess optimistic mutation simplification

**What to build:** Decide whether a smaller mutation model can preserve watched and favorite behavior.

**Phase:** 9 — Product verification and deferred decisions  
**Model:** M — Sonnet or equivalent  
**Type:** Investigation only  
**Status:** ready-for-agent

**Blocked by:** [75: Reconcile a season in one pass](75-reconcile-a-season-in-one-pass.md), [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md)

## Scope

Trace rapid toggles, refresh while pending, a failed latest request, cross-field independence and Next Up invalidation. Record the decision here, not in production code.

## Acceptance criteria

- [ ] Compare the current design against confirmed and desired state with in-flight ownership; show where a simpler model would lose information.
- [ ] Recommend retain or a narrow future migration with observable invariants and missing evidence. Do not rewrite mutation code.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [99: Decide release readiness across supported platforms](99-decide-release-readiness-across-supported-platforms.md) owns execution and any measurements.

## Findings

Pending investigation.
