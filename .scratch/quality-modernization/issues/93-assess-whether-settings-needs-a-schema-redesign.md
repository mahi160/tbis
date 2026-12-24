# 93: Assess whether Settings needs a schema redesign

**What to build:** Determine whether remaining duplicated settings state justifies a broader migration.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** M — Sonnet or equivalent  
**Type:** Investigation only  
**Status:** done

**Blocked by:** [85: Consolidate appearance and browsing effects](85-consolidate-appearance-and-browsing-effects.md)

## Scope

Trace one playback preference, one appearance choice and Reset through edit, live application and restart. Write findings here only.

## Acceptance criteria

- [ ] List the remaining sources of truth and any observed inconsistency after consolidation.
- [ ] Recommend retaining the model or a minimal staged migration with compatibility conditions. No schema changes.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md) owns execution and any measurements.

## Findings

Traced by reading the code; nothing was run for this.

| Step | Seek step | Theme | Reset |
| --- | --- | --- | --- |
| Edit | Page draft, then `SettingsChanged` | Same | Draft set to `Settings::default()` |
| Live | `apply_settings` sets the `SeekSteps` global | `theme::apply` | Same path, only changed values |
| Restart | `Config`, then `set_globals(None)` | `theme::init` | Saved like any change |

**Sources of truth:** `Config` is the persisted one. Copies are the page draft (rebuilt on each open), three globals, the Home layout, Library grouping and backdrop views, and gpui-component's theme. The Player reads the other playback preferences from `Config` when it opens, and Settings cannot be opened over it.

**Inconsistency observed:** Settings pages could stack in history, and an older draft wrote its stale values over newer ones. Fixed under ticket 84.

**By design:** Reset keeps per-series track choices, volume, sorts and the session.

**Recommendation:** keep the model. Adding a field touches `Settings`, `from_config`, `write_to`, `Default` and, if live, `apply_settings`; that is tolerable. If it grows, embed `Settings` in `Config` with `#[serde(flatten)]` under the same key names, so older files and builds keep reading it (`theme` is optional in `Config` and required in `Settings`, which needs handling).
