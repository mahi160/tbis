# 94: Verify settings consistency and update recovery

**What to build:** Confirm settings, overlays, network boundaries and recovery after failed updates.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** V — Phase verifier, with native tester where required  
**Type:** Verification gate  
**Status:** hold

**Blocked by:**
- [84: Apply changed playback settings from one place](84-apply-changed-playback-settings-from-one-place.md)
- [85: Consolidate appearance and browsing effects](85-consolidate-appearance-and-browsing-effects.md)
- [86: Move the Up Next card into the component layer](86-move-the-up-next-card-into-the-component-layer.md)
- [87: Centralize playback error presentation](87-centralize-playback-error-presentation.md)
- [88: Ignore dependency mirrors when checking for updates](88-ignore-dependency-mirrors-when-checking-for-updates.md)
- [89: Keep the macOS app launchable through interruption](89-keep-the-macos-app-launchable-through-interruption.md)
- [90: Bound Jellyfin metadata response memory](90-bound-jellyfin-metadata-response-memory.md)
- [91: Bound update downloads and release notes](91-bound-update-downloads-and-release-notes.md)
- [92: Reconcile the existing signed-release decision](92-reconcile-the-existing-signed-release-decision.md)
- [93: Assess whether Settings needs a schema redesign](93-assess-whether-settings-needs-a-schema-redesign.md)

## Scope

Use inert release fixtures, temporary bundles and controlled response bodies. Do not publish, install a real update or access signing material.

## Acceptance criteria

- [ ] Verify default, changed and reset preferences, one live effect per action, both overlay action sets and visual equivalence.
- [ ] Cover mirror releases, malformed assets, size limits with and without declared sizes, digest mismatch and interrupted macOS replacement. Record unresolved signing prerequisites.
- [ ] Record a pass or hold decision against every phase ticket, including unavailable native checks and the owner of each open risk.

## Verification protocol

Review the combined phase diff and the acceptance lists of all phase tickets. Add or complete the smallest behavior regressions that cover the changed risks, then run one integrated check batch per the [phase protocol](../PLAN.md#phase-protocol). Fix or return failures to their owner and rerun only the affected checks. Record commands, host, revision, results and unverified cases here. Do not mark the gate passed on missing required evidence.

## Evidence and decision

**HOLD.** Static checks and fixtures pass; no live run. Accepted by the owner as an exception. [Evidence](../evidence/94-phase8-gate.md)
