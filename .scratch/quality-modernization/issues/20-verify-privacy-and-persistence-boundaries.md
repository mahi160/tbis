# 20: Verify privacy and persistence boundaries

**What to build:** Demonstrate that data stays with its owner across account changes, failures and restarts.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** V — Phase verifier, with native tester where required  
**Type:** Verification gate  
**Status:** blocked (HOLD, 2026-12-23)

**Blocked by:**
- [08: Protect unrelated Windows backup files](08-protect-unrelated-windows-backup-files.md)
- [09: Clear recent searches when a session ends](09-clear-recent-searches-when-a-session-ends.md)
- [10: Isolate playback preferences by account](10-isolate-playback-preferences-by-account.md)
- [11: Prevent stale instances from restoring a session](11-prevent-stale-instances-from-restoring-a-session.md)
- [12: Reject redirects on password submission](12-reject-redirects-on-password-submission.md)
- [13: Reject redirects throughout Quick Connect](13-reject-redirects-throughout-quick-connect.md)
- [14: Authenticate scrub previews without URL tokens](14-authenticate-scrub-previews-without-url-tokens.md)
- [15: Identify the correct Jellyfin client platform](15-identify-the-correct-jellyfin-client-platform.md)
- [16: Protect unreadable mpv configuration](16-protect-unreadable-mpv-configuration.md)
- [17: Replace mpv configuration safely](17-replace-mpv-configuration-safely.md)
- [18: Keep unsaved mpv edits recoverable](18-keep-unsaved-mpv-edits-recoverable.md)
- [19: Surface ordinary preference save failures](19-surface-ordinary-preference-save-failures.md)

## Scope

Use disposable configuration directories, fake credentials, local redirect targets and Windows fixtures. Never inspect real secrets or delete real backups.

## Acceptance criteria

- [ ] Cover stale quit, account switching, password and Quick Connect redirects, preview URLs, platform labels and Windows ownership with observable outcomes.
- [x] Cover missing, unreadable, interrupted and retried saves, including an edit during debounce. Record native Windows evidence separately.
- [x] Record a pass or hold decision against every phase ticket, including unavailable native checks and the owner of each open risk.

## Verification protocol

Review the combined phase diff and the acceptance lists of all phase tickets. Add or complete the smallest behavior regressions that cover the changed risks, then run one integrated check batch per the [phase protocol](../PLAN.md#phase-protocol). Fix or return failures to their owner and rerun only the affected checks. Record commands, host, revision, results and unverified cases here. Do not mark the gate passed on missing required evidence.

## Evidence and decision

**HOLD** (2026-12-23). macOS and Linux batches pass (107 and 103 tests, strict Clippy); Windows was cross-linted only. 09, 10, 12–14, 16, 18, 19 pass; 08, 11, 15, 17 hold for native Windows and installed-update evidence. Commands, fixes made during the gate, missing coverage and risk owners: [Phase 2 gate evidence](../evidence/20-phase2-gate.md).
