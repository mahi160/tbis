# 79: Serialize ordinary preference writes

**What to build:** Frequent sort, search and settings changes stop synchronously flushing the whole configuration from input callbacks.

**Phase:** 7 — Performance and resource usage  
**Model:** L — Large reasoning model required  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [11: Prevent stale instances from restoring a session](11-prevent-stale-instances-from-restoring-a-session.md), [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md)

## Scope

Establish one ordered persistence owner and coalesce only superseded ordinary snapshots. Keep explicit barriers for login, logout and quit from the first migration. Preserve load-failure protection.

## Acceptance criteria

- [ ] The last accepted change survives restart; an earlier queued save cannot restore a forgotten session or overwrite newer values.
- [ ] Save errors remain visible, logout waits for its durability result and shutdown has a bounded completion policy.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

`config::Writer` is one thread that writes snapshots in order and skips ordinary ones already replaced. Login, logout and quit wait up to 5 s. Ordinary failures come back to the UI, which shows the notification once.
