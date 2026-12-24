# 88: Ignore dependency mirrors when checking for updates

**What to build:** Manual and automatic checks choose a valid application release, not a mirrored dependency.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md)

## Scope

Filter release candidates by application version, stable status and platform asset before selection. Preserve checksum enforcement and distinguish malformed releases from no update.

## Acceptance criteria

- [ ] A newer mirror entry cannot mask a compatible newer application release; prereleases stay excluded.
- [ ] An ambiguous or invalid eligible download is never installed and a real check failure is not called up to date.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

The updater reads the release listing itself. Only stable `vX.Y.Z` releases count, ordered by version; a newer one missing this platform's download gives way to the one before. Nothing but `v` releases in the listing is an error, not "up to date".
