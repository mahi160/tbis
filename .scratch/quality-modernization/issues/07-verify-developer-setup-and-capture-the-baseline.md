# 07: Verify developer setup and capture the baseline

**What to build:** Establish a reproducible comparison point before changing user behavior.

**Phase:** 1 — Development environment and baseline  
**Model:** V — Phase verifier, with native tester where required  
**Type:** Verification gate  
**Status:** runtime baseline deferred; Phase 2 hold lifted by owner

**Blocked by:**
- [01: Document the working macOS build environment](01-document-the-working-macos-build-environment.md)
- [02: Check formatting once per change](02-check-formatting-once-per-change.md)
- [03: Enforce strict Clippy on Linux](03-enforce-strict-clippy-on-linux.md)
- [04: Enforce strict Clippy on macOS](04-enforce-strict-clippy-on-macos.md)
- [05: Publish the release branch and tag together](05-publish-the-release-branch-and-tag-together.md)
- [06: Disambiguate platform development notes](06-disambiguate-platform-development-notes.md)

## Scope

Start with the documented macOS environment. Inspect workflow triggers and simulate ref rejection only in a disposable local repository; never publish.

## Acceptance criteria

- [x] Record build, format, lint, test counts and available OS evidence; compare with the prior 95 passing tests and distinguish dependency warnings.
- [x] Record host, revision, executable size, cold and warm Home timings, idle CPU and memory, Library size and fixture conditions where available. Label missing measurements explicitly.
- [x] Record a pass or hold decision against every phase ticket, including unavailable native checks and the owner of each open risk.

These boxes record completion of reporting, not a pass for unavailable checks or measurements.

## Verification protocol

Review the combined phase diff and the acceptance lists of all phase tickets. Add or complete the smallest behavior regressions that cover the changed risks, then run one integrated check batch per the [phase protocol](../PLAN.md#phase-protocol). Fix or return failures to their owner and rerun only the affected checks. Record commands, host, revision, results and unverified cases here. Do not mark the gate passed on missing required evidence.

## Evidence and decision

**HOLD — 2026-12-15. Phase 2 remains blocked.** Full commands, outcomes, environment, baseline and provenance: [verification evidence](../evidence/07-verification.md). Reusable local-only regression: [atomic publication script](../evidence/07-atomic-publication.py).

Starting revision `cfbaab612c9669c4bf491722731713473ac67139`; all six implementation statuses confirmed **implemented, awaiting gate** before verification. Pre-existing seven-file product diff and scratch backlog preserved. macOS fresh-shell batch passed fmt, strict release Clippy, **95/95 tests** (same as prior audit), and fresh release build. Artifact **36,964,896 bytes**. Actual Cargo runs still emit the `block 0.1.6` future-compatibility notice; stored diagnostic names **SSheldon/rust-block**, “static of uninhabited type.” Fresh build also warns about unused manifest dependency `zip`. No dependency versions changed.

| Ticket | Decision / updated status | Evidence or remaining owner |
| --- | --- | --- |
| 01 | PASS / done | Native macOS discovery/build/tests; unset/populated search paths |
| 02 | PASS / done | Rust-only update ffca878: actual PR run 49839963613 ran one passing independent Formatting job |
| 03 | PASS / done | Native Ubuntu 24.04.5 x86-64 / Rust 1.99.1 setup, build, 91 tests and strict all-target release Clippy passed |
| 04 | PASS / done | Native strict lint + warning regression; workflow publication dependencies inspected; Windows workflow unchanged |
| 05 | PASS / done | Local atomic success/rejection/unsupported scenarios and fail-fast release-marker assertions |
| 06 | PASS / done | Titled links/statuses/native requirements checked; current warning provenance/owner recorded |
| 07 | HOLD / blocked | Matching isolated guest Home CPU/RSS measured (six intervals); cold/warm timings n=0, fixture/Library/display conditions incomplete. Owner + native macOS tester |

No native Windows or Linux application session verified. No actual GitHub PR/release run claimed; release dependency conclusions are inspection, not dispatch evidence. No performance claim. Maintainer/ticket 98 owns downstream warning tracking; upstream block owner is SSheldon/rust-block. Do not upgrade dependencies in this gate. No commit, real push/tag, app install or release authorized.

## Hold follow-up — 2026-12-16

[Follow-up evidence](../evidence/07-hold-followup.md): CI owner selected per-workflow-run formatting; trigger ambiguity closed without changing policy. Existing native Linux run 46576786233 at exact HEAD passed build and 90 tests but lacks Clippy and emitted two app dead-code warnings. No actual PR formatting run found in the bounded query. Owner offered a Jellyfin user; approved isolated session and capture scope still pending, so runtime samples remain n=0. No Cargo reruns or provisioning. **All ticket statuses retained; gate remains HOLD.**

## Latest resolution attempt — 2026-12-16, 15:25–15:29 UTC

**HOLD retained; statuses unchanged.** Read-only CI recheck again returned no Linux PR runs or new strict-Clippy evidence. Repository owner uses GitHub Actions Free; no dispatch/publishing or runner provisioning authorized. Owner offered guest access and reported isolated-session readiness with metrics-only scope, but the only observed process is installed app 0.12.0, with a different executable hash from the gate artifact; the repository release artifact is absent. Five process-only samples are recorded explicitly as non-acceptance observations, not idle Home or comparable gate measurements. No saved credentials read or account changed. Qualifying runtime baseline remains n=0. See [follow-up evidence](../evidence/07-hold-followup.md#subsequent-owner-assisted-attempt--2026-12-16-15251529-utc). Reuse all passing checks and historical Linux build/tests; dependencies and pre-existing product edits preserved. Phase 2 remains blocked.

## Authorized execution — 2026-12-16

**HOLD, real execution evidence obtained.** Owner explicitly authorized the proposed workflow commit/push/PR and local build. Published only the two workflow files as `33ba94d` on `ticket-07-ci-evidence`, opened [PR #2](https://github.com/mahi160/tbis/pull/2), and preserved other edits uncommitted. PR run 49833936195 passed one independent Formatting job, native Ubuntu 24.04.5 x86-64 / Rust 1.99.1 build and **90 tests**; strict Clippy actually failed **exit 101** on the two previously observed dead-code issues plus `Surface` large-enum-variant. Enforcement is verified; current lint cleanliness is not. Actual Rust-only PR/update still unrun.

Fresh macOS release build passed (**2m 10s**, confirmed `Compiling tbis`), exactly matching the prior artifact size/hash. Launched with a new 0700 temporary HOME; owner authenticated guest and confirmed Home ready. Six approximately 5-second input-idle intervals measured CPU **37.935–42.149%** of one CPU (whole-window **40.473%**), RSS **556496–575504 KiB**. No comparable cold/warm actionable timing or full fixture conditions obtained. Current block/zip build notices reproduced; dependencies unchanged. No merge, tag, dispatch, app installation or release. See [full authorized execution evidence](../evidence/07-authorized-ci-baseline.md). These results supersede earlier missing-execution/session statements, not retained passing checks. Isolated guest app/profile left open; credentials were not read or published.

## CI holds resolved — 2026-12-16

**02/03 PASS; 07 HOLD for runtime baseline only.** Owner authorized the three app lint fixes and commit/push to PR #2. Rust-only update `ffca878` passed actual pull_request run [49839963613](https://github.com/mahi160/tbis/actions/runs/49839963613): exactly one independent Formatting job, native Ubuntu 24.04.5 x86-64 / Rust 1.99.1 Clippy setup, locked release build, **91 tests** and strict all-target release Clippy. No new suppressions/dependency changes. One new Linux guard-lifetime test explains the 90 → 91 count. Local corrected fmt, strict macOS Clippy and two focused Now Playing tests passed. Earlier native warning failure remains enforcement evidence. Full commands/results/limitations: [lint resolution evidence](../evidence/07-linux-lint-resolution.md).

All Phase 1 implementation tickets 01–06 are now **done**. Remaining owner/native macOS tester work is the comparable baseline: repeated cold/warm actionable Home timing, Library/fixture/workload/art/network conditions, exact theme/display scale and available GPU/footprint coverage. Existing isolated guest CPU/RSS observations are retained with original conditions/revision; no new runtime samples here. No merge/tag/dispatch/install/release. Documentation edits and dependencies preserved. Phase 2 remains blocked.

## Owner-authorized release exception — 2026-12-16

Owner subsequently requested PR merge/release, explicitly approved safe reconciliation with newer prod (preserving its dependencies and Linux packaging), and approved the required Linux compiler-pin correction plus cancellation/retry after an actual dependency/compiler failure. PR #2 is merged at `604e348`; prod integration is `9bbca7f`, compiler correction `80dadfe`. Native macOS integration passed fmt/strict Clippy/**134 tests**. Release retry [49850996384](https://github.com/mahi160/tbis/actions/runs/49850996384) is in progress/queued as last observed; publication is **not yet verified**. See [authorization, commands, checks and run evidence](../evidence/07-release-exception.md).

This is an explicit operational release exception, **not** a baseline pass. Ticket 07 stays HOLD, Phase 2 stays blocked. Original dirty edits and dependency versions preserved; no original gate measurements are silently reattributed to the newer production code. Existing approved CI release may continue; no blanket authorization for unrelated releases or future publication.

## Flatpak release follow-up — 2026-12-17

Owner authorized fixing the separate sandbox compiler after actual release attempt 2 passed macOS/Windows/native Linux (**130 tests**) but failed Flatpak on SDK Rust **1.98.0** versus host **1.100.1**. Commit `4ccc7dd` pins a checksum-verified build-only Rust 1.100.1 module, cleans it from the exported app, and preserves Cargo versions, native library pins, permissions and publication gates. New [release run 49973250454](https://github.com/mahi160/tbis/actions/runs/49973250454) started; sandbox success/publication remain unverified. Full checks and limitations: [Flatpak fix evidence](../evidence/07-flatpak-toolchain-fix.md). **07 remains HOLD** for baseline measurements; no Phase 2 work.

## Owner decision — 2026-12-22

After requesting Phase 2, the owner explicitly said “lift the hold.” This supersedes the earlier Phase 2 stop: work may begin at [ticket 08](08-protect-unrelated-windows-backup-files.md). It is not a PASS for ticket 07. No new runtime measurements were taken; the comparable cold/warm Home timing and fixture evidence remains outstanding. Do not use the partial baseline to claim a speedup or close a later performance gate.

## Historical blocker-resolution prompt

For recovering the deferred measurements only. The Phase 2 stop in the quoted prompt is superseded by the owner decision above.

> Recommended model: V — Phase verifier, with native macOS tester for the remaining baseline.
>
> Work only on ticket 07's remaining runtime-baseline hold, `.scratch/quality-modernization/issues/07-verify-developer-setup-and-capture-the-baseline.md`. Read AGENTS.md, the Working agreement, Next-ticket prompt and Phase protocol in `.scratch/quality-modernization/PLAN.md`, tickets 01–07, `.scratch/quality-modernization/evidence/07-verification.md`, and the authorized baseline/lint follow-ups. Preserve existing edits. Phase 2 is not eligible.
>
> Read `.scratch/quality-modernization/evidence/07-linux-lint-resolution.md`. Tickets 01–06 are PASS/done: reuse actual Rust-only PR run 49839963613 at ffca878, native Ubuntu 24.04.5 x86-64 / Rust 1.99.1 build/91 tests/strict Clippy, macOS affected checks, prior documentation and disposable atomic-publication evidence. Per-workflow-run formatting policy and actual Rust-only scheduling are resolved; do not reopen or rerun them unchanged. No CI/source fixes remain assigned. Owner-authorized commits/pushes are complete; no merge, future publication, dispatch, provisioning, installation or release is authorized.
>
> A matching release executable and isolated authenticated guest Home session now exist; path, PID, provenance and six input-idle CPU/RSS intervals are in the private local evidence. Reconfirm process/profile readiness without reading saved credentials. Do not persist the supplied private server locator or publish the profile/evidence. Owner performed guest login; metrics-only approval remains. Complete comparable cold/warm Home time to actionable content with explicit cache/start/end definitions, repeated counts/ranges, Library size, workload/art/network conditions, exact theme/display scale and available GPU data. Retain existing CPU/RSS observations with their battery/background-workload limitations; repeat only if changed code/conditions require it. No performance claim or CPU-regression fix is authorized by these samples. No passwords/tokens in chat, normal account replacement, real account mutations or app installation. If required observations remain unavailable, retain HOLD and name owner/native tester.
>
> Reuse recorded passing macOS checks, documentation checks and disposable atomic scenarios; rerun only checks affected by blocker fixes, not the whole unchanged Cargo batch. Never publish real refs or releases. If a required rerun emits the block 0.1.6 notice, report current emission separately from Cargo's stored diagnostic and use actual upstream spelling SSheldon/rust-block. Preserve dependency versions; track block and unused zip warnings with the maintainer/ticket 98. Record actual commands/results, acceptance evidence and missing native coverage; update per-ticket decisions/statuses and plan overview. Do not commit, push, tag, install or release. On hold provide a copy-ready blocker prompt; only on recorded Phase 1 pass provide ticket 08's complete next prompt and recommended model. Stop without starting another ticket.
