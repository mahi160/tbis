# 89: Keep the macOS app launchable through interruption

**What to build:** An interrupted application replacement leaves a launchable, validated installation or an independently reachable recovery mechanism.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** L — Large reasoning model required  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md)

## Scope

Confirm supported native atomic replacement on the minimum OS and same-volume staging. Preserve validation, rollback and recovery evidence. No real installation changes during development.

## Acceptance criteria

- [ ] A simulated interruption at each handoff leaves an accessible known-good bundle; a failed rollback never destroys the only copy.
- [ ] Normal update, permission failure and relaunch are covered using disposable bundles; no unverified payload is activated.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

macOS exchanges the new and installed bundles with one `renamex_np(RENAME_SWAP)` after the signature check, so there is no moment without an app. Available since macOS 10.12; the minimum is 13. **Limit:** a disk that cannot swap (HFS+ and some external volumes, as far as I know; not tried) now refuses the update and says to download it. Cleanup of `old.app` backups from older versions is unchanged.
