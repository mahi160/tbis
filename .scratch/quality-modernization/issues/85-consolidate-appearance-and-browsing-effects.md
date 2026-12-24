# 85: Consolidate appearance and browsing effects

**What to build:** Appearance changes update only affected views using the same settings application path.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [84: Apply changed playback settings from one place](84-apply-changed-playback-settings-from-one-place.md)

## Scope

Move theme, backdrop, Home layout and Library grouping decisions into the established apply step. Keep the UI editor responsible for editing, not global dispatch.

## Acceptance criteria

- [ ] Changing a theme does not reload unrelated Libraries; switching grouping updates both relevant tabs.
- [ ] Reset and repeated changes leave one consistent theme and layout without redundant refreshes.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Theme moved from the Settings page into `apply_settings`, beside backdrops, Home layout and Library grouping. The page only edits and emits.
