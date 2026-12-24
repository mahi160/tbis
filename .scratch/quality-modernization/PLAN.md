# tbis quality and modernization

Audit baseline: `cfbaab6`. This is a local backlog with gate decisions recorded as evidence becomes available. The owner [lifted the Phase 2 hold](issues/07-verify-developer-setup-and-capture-the-baseline.md#owner-decision--2026-12-22) on 2026-12-22. Ticket 07's runtime baseline is deferred, not passed. **01–06 are PASS/done.** Owner-authorized Rust-only fixes at `ffca878` passed actual PR Formatting and native Ubuntu 24.04.5 x86-64 / Rust 1.99.1 build, **91 tests** and strict Clippy; 02/03's CI holds are closed. Per-workflow-run policy stays confirmed. Matching isolated guest Home CPU/RSS samples are recorded, but cold/warm actionable timings and full fixture conditions remain incomplete. [Latest CI evidence](evidence/07-linux-lint-resolution.md); [baseline evidence](evidence/07-authorized-ci-baseline.md). Phase 2 opens at ticket 08 under the owner exception.

**Owner release exception (2026-12-16):** PR #2 merged; owner approved reconciliation with newer prod and a compiler-pin fix/cancel/retry after a real Linux build failure. That retry passed macOS/Windows/native Linux but failed inside Flatpak's older Rust SDK. Owner authorized a checksum-pinned sandbox compiler fix at `4ccc7dd`; new release [49973250454](https://github.com/mahi160/tbis/actions/runs/49973250454) is running (2026-12-17), publication not yet verified. This does **not** pass 07 or open Phase 2. [Operational evidence](evidence/07-release-exception.md); [latest Flatpak fix](evidence/07-flatpak-toolchain-fix.md).

**99 tickets:** 80 implementation slices, 10 investigation or evidence-preparation tickets, and 9 phase gates. Testing belongs to the gates, not to individual changes.

| Phase | Work | Gate | Exit decision |
| --- | --- | --- | --- |
| 1. Development environment and baseline | 01–06 | [07](issues/07-verify-developer-setup-and-capture-the-baseline.md) | **Runtime baseline deferred by owner; not passed.** 01–06 pass. Remaining evidence: cold/warm timings and comparable fixtures. Owners: product/repository owner + native macOS tester. [Latest evidence](evidence/07-linux-lint-resolution.md) |
| 2. Privacy, credentials and data protection | 08–19 | [20](issues/20-verify-privacy-and-persistence-boundaries.md) | **PASS** (2026-12-23). macOS, Linux and native Windows checks, including installed-update relaunch on Windows and macOS. Owner accepted the macOS system-quit draft loss. Phase 3 is open at ticket 21. [Evidence](evidence/20-phase2-gate.md) |
| 3. Playback correctness and lifecycle | 21–33 | [34](issues/34-verify-playback-transitions-and-pip-teardown.md) | **PASS with exceptions** (owner, 2026-12-23). macOS only, plus a real-server check; Windows and Linux/Flatpak app runs are not done. Open: launch abort on an unloadable config and a held sleep assertion (both pre-existing). Phase 4 is open at ticket 35. [Evidence](evidence/34-phase3-gate.md) |
| 4. Navigation and Search | 35–44 | [45](issues/45-verify-navigation-and-search-restoration.md) | **PASS** (2026-12-23), macOS with a fake server, then spot-checked against a real server; Windows and Linux/Flatpak app runs not covered. Three owner choices open (38, 42, 44). Phase 5 is open at ticket 46. [Evidence](evidence/45-phase4-gate.md) |
| 5. Home, Library and Series recovery | 46–58 | [59](issues/59-verify-progressive-browsing-and-recovery.md) | **PASS** (2026-12-23), macOS against a real server behind a fault-injecting proxy; Next Up, native reduced motion, other themes, Windows and Linux/Flatpak not covered. Phase 6 is open at ticket 60. [Evidence](evidence/59-phase5-gate.md) |
| 6. Keyboard, pointer and player interaction | 60–72 | [73](issues/73-verify-keyboard-and-pointer-journeys.md) | **HOLD** (2026-12-23): static checks pass; no live run. Owner accepted the hold as an exception; Phase 7 is open at ticket 74. [Evidence](evidence/73-phase6-gate.md) |
| 7. Performance and resource usage | 74–82 | [83](issues/83-verify-performance-with-comparable-workloads.md) | **HOLD**: static checks pass; no live run or measurement. Owner accepted the hold as an exception; Phase 8 is open at ticket 84. [Evidence](evidence/83-phase7-gate.md) |
| 8. Settings, component boundaries and updater recovery | 84–93 | [94](issues/94-verify-settings-consistency-and-update-recovery.md) | **HOLD**: static checks and fixtures pass; no live run. Owner accepted the hold as an exception. [Evidence](evidence/94-phase8-gate.md) |
| 9. Product verification and deferred decisions | 95–98 | [99](issues/99-decide-release-readiness-across-supported-platforms.md) | **HOLD**: 95–98 done; not ready to release. [Decision](evidence/99-release-decision.md) |

## Working agreement

1. Read the project rules, domain terminology and one ticket. Check its **Blocked by** links before editing. The status label indicates assignment suitability, not permission to ignore blockers. Start only the earliest open phase. Within it, take the lowest unblocked number unless a different independent slice is more useful.
2. One fresh context per ticket, one writer at a time. Independent read-only investigations may overlap. Search for the behavior named in the ticket and read its direct callers. Preserve user changes. Do not load the whole backlog into a worker.
3. Recheck the original observation against today's code. The audit mixed confirmed defects and risks. If behavior already works, cite evidence and hand the disputed case to the gate instead of changing code to match a hypothesis. If a model needs to decide a new product policy, add a dependency, change a trust boundary beyond scope or substantially expand a slice, stop and escalate.
4. Preserve the component and token rules. Use the shared button family, theme roles, native controls and accessible focus. Keep app data and policy out of visual components. Do not create a generic framework, add dependencies, upgrade unrelated packages or push a source file past 1,000 lines without a specific decomposition decision.
5. Keep migrations additive until callers move. Examples: ordinary termination → quit → encoder cleanup and ordered reporting; visible destination → title bar and Back → search restoration. Remove obsolete paths only after the last caller moves. Preserve persisted data and existing error handling.
6. Implementation handoff: record changed behavior, scope, open questions and the acceptance scenarios the gate must exercise. Mark **implemented, awaiting gate** when ready. No per-ticket test execution, build, lint or screenshot pass. A same-phase implementation blocker is satisfied by that handoff, not by running the next gate. Investigations deliver written evidence or a protocol in the ticket, not product changes.
7. The verifier ticks criteria against evidence and marks work **done** or **blocked**. A prior phase gate is satisfied only by a recorded pass. A hold blocks the next phase unless the owner explicitly accepts a documented exception. Never treat a missing native run as passed. No commit, push, tag, real install or release is authorized by this plan.

8. After each ticket handoff, including investigations and verification gates, give the user a copy-ready prompt for the next eligible ticket and stop. Never start it automatically. Choose the lowest unfinished number whose blockers are satisfied in the open phase. After a gate passes, advance to the next phase. On hold, give a prompt to resolve the blocker instead. After the final pass, report completion.

### Next-ticket prompt

Fill in the actual values below. Use the next ticket’s model and include only the handoff details it needs. For the verification instruction, defer checks to the named gate for ordinary work; for a gate, request the phase protocol and a recorded pass or hold.

> Recommended model: [model]. Work only on [number, title and repository-relative ticket path]. Read the Working agreement in `.scratch/quality-modernization/PLAN.md` and the ticket. [Relevant blocker handoff.] [Verification instruction.] Update the ticket status and handoff, then provide a copy-ready prompt for the next eligible ticket and stop.

## Model routing

| Code | Allocation | Count | Assignment |
| --- | --- | ---: | --- |
| S | Luna / Haiku | 52 | Follow the bounded behavior and reuse an existing pattern. |
| M | Sonnet or equivalent | 32 | Coordinate adjacent UI, async or protocol behavior. |
| L | Large reasoning model required | 6 | Own lifecycle, persistence or native recovery invariants. |
| V | Phase verifier, with native tester where required | 9 | Review and verify the whole phase; request native evidence where needed. |

**Reserve larger reasoning models for** [11](issues/11-prevent-stale-instances-from-restoring-a-session.md), [24](issues/24-unify-ordinary-playback-termination.md), [27](issues/27-order-reports-across-playback-replacements.md), [35](issues/35-give-visible-content-one-navigation-decision.md), [79](issues/79-serialize-ordinary-preference-writes.md), [89](issues/89-keep-the-macos-app-launchable-through-interruption.md). Model labels are routing guidance, not automatic model switches. For a low-cost worker, supply just the ticket, these working rules and the relevant blocker handoff. Do not delegate unresolved architecture choices to a small model.

## Phase protocol

- At phase start, note the revision and any pre-existing working-tree edits in the gate. At phase end, inspect the combined changes once. Exercise every ticket’s acceptance list, not just the gate summary. Use the smallest meaningful regression tests for changed behavior. Prefer public behavior, real owned code, controlled network boundaries and disposable files. Never weaken an assertion to turn a failure green.
- Group work into **one verification batch per phase**. On macOS use the documented Homebrew libarchive environment from Phase 1. The audit saw 95 tests pass after correcting that environment. This is a reference, not a required test count. Do not repeat Cargo checks for unchanged documentation-only work.
- For affected Rust work run `cargo fmt --all -- --check`, `cargo clippy --release --all-targets --locked -- -D warnings` and `cargo test --release --locked` once at the gate. For native delivery or screenshot evidence also run `cargo build --release --locked`. Confirm the app build actually compiled tbis before trusting visual evidence; follow project instructions if stale. Record actual commands, results, any compatibility warnings and missing platform coverage.
- Run changed behavior in the relevant native environment. A macOS pass does not verify Windows cleanup or Linux video. Record whether evidence comes from unit tests, a controlled server, an actual native session or inspection. Do not expose account tokens, private titles, server addresses or real credentials in logs or screenshots.
- UI evidence: use the minimum 800 × 560 window and a representative desktop size, every bundled theme where visuals changed, keyboard and pointer operation, reduced motion, long text, missing art, loading, partial errors and recoveries. Check focus after Back, resizing, switching windows and closing a menu. Include bright backgrounds for overlay contrast. Reuse captures only for the same relevant build and scenario.
- Performance evidence: keep hardware, build profile, workload, server and viewport comparable. Record cold and warm cases separately, sample counts and ranges, time to actionable content, CPU, memory and available GPU data. Do not infer speedups from source changes. Missing measurements mean no performance claim.
- When a check fails, identify the responsible slice, fix the cause and rerun only affected checks. Record evidence, unresolved risk, owner and **pass/hold** in the gate, then update the overview. The final gate requests a release decision; it does not publish a release.

## Deferred decisions

These are investigation-only, not approval for the associated product changes. Record a recommendation, supporting evidence, unresolved questions and the smallest follow-up. Where a gate supplies measurements, submit the protocol first; the verifier fills in results without creating a circular dependency.

| Decision | Ticket |
| --- | --- |
| Browsing during PiP | [33](issues/33-assess-browsing-while-pip-continues.md) |
| Library paging, lightweight summaries and poster cache limits | [80](issues/80-measure-library-metadata-and-search-cost.md), [81](issues/81-measure-poster-memory-and-cache-reuse.md), [82](issues/82-assess-paging-without-weakening-search.md) |
| Release authenticity | [92](issues/92-reconcile-the-existing-signed-release-decision.md) — retain the [existing owner-managed signing decision](../roadmap/issues/27-signed-releases.md); no key or secret operations |
| Settings schema replacement | [93](issues/93-assess-whether-settings-needs-a-schema-redesign.md) |
| UI scaling and wholesale redesign, assessed separately | [96](issues/96-assess-interface-scaling-and-the-need-for-visual-redesign.md) |
| Optimistic mutation rewrite | [97](issues/97-assess-optimistic-mutation-simplification.md) |
| Dependency upgrades | [98](issues/98-assess-dependency-maintenance-separately.md) |

## Ticket index

The linked ticket is authoritative for scope and status. Dependencies include earlier gates where a ticket has no other path through the phase boundary. A gate includes all work in its phase. Only Phase 1 is open initially.

### Phase 1 — Development environment and baseline

Make local setup agree with CI. Record reproducible pre-change workloads before work on the app. Do not publish anything.

| # | Ticket | Model | Blocked by |
| --- | --- | --- | --- |
| 01 | [Document the working macOS build environment](issues/01-document-the-working-macos-build-environment.md) | S | None |
| 02 | [Check formatting once per change](issues/02-check-formatting-once-per-change.md) | S | None |
| 03 | [Enforce strict Clippy on Linux](issues/03-enforce-strict-clippy-on-linux.md) | S | None |
| 04 | [Enforce strict Clippy on macOS](issues/04-enforce-strict-clippy-on-macos.md) | S | None |
| 05 | [Publish the release branch and tag together](issues/05-publish-the-release-branch-and-tag-together.md) | S | None |
| 06 | [Disambiguate platform development notes](issues/06-disambiguate-platform-development-notes.md) | S | None |
| 07 | [Verify developer setup and capture the baseline](issues/07-verify-developer-setup-and-capture-the-baseline.md) | V | 01, 02, 03, 04, 05, 06 |

### Phase 2 — Privacy, credentials and data protection

Protect unowned files first. Establish what belongs to the device, the active account and the current session. Preserve an intentional logout even on write conflicts.

| # | Ticket | Model | Blocked by |
| --- | --- | --- | --- |
| 08 | [Protect unrelated Windows backup files](issues/08-protect-unrelated-windows-backup-files.md) | M | 07 |
| 09 | [Clear recent searches when a session ends](issues/09-clear-recent-searches-when-a-session-ends.md) | S | 07 |
| 10 | [Isolate playback preferences by account](issues/10-isolate-playback-preferences-by-account.md) | M | 07 |
| 11 | [Prevent stale instances from restoring a session](issues/11-prevent-stale-instances-from-restoring-a-session.md) | L | 07 |
| 12 | [Reject redirects on password submission](issues/12-reject-redirects-on-password-submission.md) | S | 07 |
| 13 | [Reject redirects throughout Quick Connect](issues/13-reject-redirects-throughout-quick-connect.md) | S | 07 |
| 14 | [Authenticate scrub previews without URL tokens](issues/14-authenticate-scrub-previews-without-url-tokens.md) | M | 07 |
| 15 | [Identify the correct Jellyfin client platform](issues/15-identify-the-correct-jellyfin-client-platform.md) | S | 07 |
| 16 | [Protect unreadable mpv configuration](issues/16-protect-unreadable-mpv-configuration.md) | S | 07 |
| 17 | [Replace mpv configuration safely](issues/17-replace-mpv-configuration-safely.md) | S | 07 |
| 18 | [Keep unsaved mpv edits recoverable](issues/18-keep-unsaved-mpv-edits-recoverable.md) | M | 16, 17 |
| 19 | [Surface ordinary preference save failures](issues/19-surface-ordinary-preference-save-failures.md) | S | 07 |
| 20 | [Verify privacy and persistence boundaries](issues/20-verify-privacy-and-persistence-boundaries.md) | V | 08, 09, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19 |

### Phase 3 — Playback correctness and lifecycle

Keep a single completion decision per load and correct identity through negotiation, reporting and teardown. Keep native video ownership and the in-process PiP design intact.

| # | Ticket | Model | Blocked by |
| --- | --- | --- | --- |
| 21 | [Honor Direct Stream negotiation](issues/21-honor-direct-stream-negotiation.md) | M | 20 |
| 22 | [Carry the selected media source through playback](issues/22-carry-the-selected-media-source-through-playback.md) | M | 21 |
| 23 | [Reject missing encoder session identifiers](issues/23-reject-missing-encoder-session-identifiers.md) | S | 21 |
| 24 | [Unify ordinary playback termination](issues/24-unify-ordinary-playback-termination.md) | L | 20 |
| 25 | [Use the same finalization decisions on quit](issues/25-use-the-same-finalization-decisions-on-quit.md) | M | 24 |
| 26 | [Release encoders cancelled before playback starts](issues/26-release-encoders-cancelled-before-playback-starts.md) | M | 23, 25 |
| 27 | [Order reports across playback replacements](issues/27-order-reports-across-playback-replacements.md) | L | 25 |
| 28 | [Coalesce obsolete playback progress](issues/28-coalesce-obsolete-playback-progress.md) | M | 27 |
| 29 | [Protect resume position on premature termination](issues/29-protect-resume-position-on-premature-termination.md) | M | 24 |
| 30 | [Honor automatic segment skipping in PiP](issues/30-honor-automatic-segment-skipping-in-pip.md) | S | 20 |
| 31 | [Close PiP when authentication expires](issues/31-close-pip-when-authentication-expires.md) | M | 24 |
| 32 | [Allow native PiP closure after owner loss](issues/32-allow-native-pip-closure-after-owner-loss.md) | S | 20 |
| 33 | [Assess browsing while PiP continues](issues/33-assess-browsing-while-pip-continues.md) (investigation) | M | 31 |
| 34 | [Verify playback transitions and PiP teardown](issues/34-verify-playback-transitions-and-pip-teardown.md) | V | 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33 |

### Phase 4 — Navigation and Search

Use the visible destination to decide Back and tab selection. Preserve the user’s query, position and context across details. Keep successful results under partial failure.

| # | Ticket | Model | Blocked by |
| --- | --- | --- | --- |
| 35 | [Give visible content one navigation decision](issues/35-give-visible-content-one-navigation-decision.md) | L | 34 |
| 36 | [Align the title bar with visible content](issues/36-align-the-title-bar-with-visible-content.md) | S | 35 |
| 37 | [Dismiss the visible search before hidden details](issues/37-dismiss-the-visible-search-before-hidden-details.md) | S | 35 |
| 38 | [Return from a search result to the same query](issues/38-return-from-a-search-result-to-the-same-query.md) | M | 37 |
| 39 | [Restore the search scroll anchor](issues/39-restore-the-search-scroll-anchor.md) | S | 38 |
| 40 | [Make recent search actions survive focus changes](issues/40-make-recent-search-actions-survive-focus-changes.md) | S | 35 |
| 41 | [Indicate pending server results alongside local matches](issues/41-indicate-pending-server-results-alongside-local-matches.md) | S | 34 |
| 42 | [Keep successful search categories on partial failure](issues/42-keep-successful-search-categories-on-partial-failure.md) | M | 34 |
| 43 | [Retry only a failed search category](issues/43-retry-only-a-failed-search-category.md) | S | 42 |
| 44 | [Refresh matching search items in place](issues/44-refresh-matching-search-items-in-place.md) | S | 34 |
| 45 | [Verify navigation and search restoration](issues/45-verify-navigation-and-search-restoration.md) | V | 35, 36, 37, 38, 39, 40, 41, 42, 43, 44 |

### Phase 5 — Home, Library and Series recovery

Optimize for the first usable playback row, not the last completed request. Keep successful sections interactive and make stale data distinguishable from the current selection.

| # | Ticket | Model | Blocked by |
| --- | --- | --- | --- |
| 46 | [Show Continue Watching without waiting for Home](issues/46-show-continue-watching-without-waiting-for-home.md) | M | 45 |
| 47 | [Publish Next Up independently](issues/47-publish-next-up-independently.md) | S | 46 |
| 48 | [Keep the default Movies and Series rows independent](issues/48-keep-the-default-movies-and-series-rows-independent.md) | S | 46 |
| 49 | [Show successful Modern Library rows progressively](issues/49-show-successful-modern-library-rows-progressively.md) | M | 46 |
| 50 | [Retry a failed Home section in place](issues/50-retry-a-failed-home-section-in-place.md) | S | 47, 48, 49 |
| 51 | [Display the Hero before enrichment finishes](issues/51-display-the-hero-before-enrichment-finishes.md) | M | 46 |
| 52 | [Provide a persistent Hero pause control](issues/52-provide-a-persistent-hero-pause-control.md) | S | 45 |
| 53 | [Respect reduced motion and focus on the Hero](issues/53-respect-reduced-motion-and-focus-on-the-hero.md) | S | 52 |
| 54 | [Suspend the Hero when not visible](issues/54-suspend-the-hero-when-not-visible.md) | S | 52 |
| 55 | [Commit Library sorting with its results](issues/55-commit-library-sorting-with-its-results.md) | M | 45 |
| 56 | [Keep the selected Library after discovery errors](issues/56-keep-the-selected-library-after-discovery-errors.md) | S | 45 |
| 57 | [Reset the Episode list on a season change](issues/57-reset-the-episode-list-on-a-season-change.md) | S | 45 |
| 58 | [Retry failed Series or Episode loads](issues/58-retry-failed-series-or-episode-loads.md) | S | 45 |
| 59 | [Verify progressive browsing and recovery](issues/59-verify-progressive-browsing-and-recovery.md) | V | 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58 |

### Phase 6 — Keyboard, pointer and player interaction

Make primary journeys possible without a pointer. Preserve current visual tokens, focus visibility, directional browsing and conventional control activation.

| # | Ticket | Model | Blocked by |
| --- | --- | --- | --- |
| 60 | [Make the Settings sidebar keyboard accessible](issues/60-make-the-settings-sidebar-keyboard-accessible.md) | S | 59 |
| 61 | [Make a poster usable without hover](issues/61-make-a-poster-usable-without-hover.md) | M | 59 |
| 62 | [Move through the Library grid with arrows](issues/62-move-through-the-library-grid-with-arrows.md) | M | 61 |
| 63 | [Restore Library focus after resize or Back](issues/63-restore-library-focus-after-resize-or-back.md) | S | 62 |
| 64 | [Give Continue Watching and Next Up keyboard actions](issues/64-give-continue-watching-and-next-up-keyboard-actions.md) | S | 61 |
| 65 | [Navigate Home rows from the keyboard](issues/65-navigate-home-rows-from-the-keyboard.md) | M | 61, 64 |
| 66 | [Activate Episode rows without a pointer](issues/66-activate-episode-rows-without-a-pointer.md) | S | 59 |
| 67 | [Restore keyboard focus to a Search result](issues/67-restore-keyboard-focus-to-a-search-result.md) | S | 38, 61 |
| 68 | [Enlarge Hero target areas and enable keyboard selection](issues/68-enlarge-hero-target-areas-and-enable-keyboard-selection.md) | S | 52, 59 |
| 69 | [Reveal full card titles on hover and focus](issues/69-reveal-full-card-titles-on-hover-and-focus.md) | S | 61, 64 |
| 70 | [Keep player shortcuts out of focused controls](issues/70-keep-player-shortcuts-out-of-focused-controls.md) | M | 59 |
| 71 | [Keep PiP seeking independent of main-window geometry](issues/71-keep-pip-seeking-independent-of-main-window-geometry.md) | M | 59 |
| 72 | [Offer a clickable return from PiP](issues/72-offer-a-clickable-return-from-pip.md) | S | 59 |
| 73 | [Verify keyboard and pointer journeys](issues/73-verify-keyboard-and-pointer-journeys.md) | V | 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72 |

### Phase 7 — Performance and resource usage

Reduce foreground work, repeated scans and obsolete writes without compromising data durability. Measure before changing cache sizes or paging.

| # | Ticket | Model | Blocked by |
| --- | --- | --- | --- |
| 74 | [Compute Watch Stats away from the UI](issues/74-compute-watch-stats-away-from-the-ui.md) | S | 73 |
| 75 | [Reconcile a season in one pass](issues/75-reconcile-a-season-in-one-pass.md) | S | 73 |
| 76 | [Share poster action data in the Library](issues/76-share-poster-action-data-in-the-library.md) | S | 73 |
| 77 | [Reuse the poster action pattern in Search and Home](issues/77-reuse-the-poster-action-pattern-in-search-and-home.md) | S | 76 |
| 78 | [Limit offscreen Episode rendering](issues/78-limit-offscreen-episode-rendering.md) | M | 57, 66, 73 |
| 79 | [Serialize ordinary preference writes](issues/79-serialize-ordinary-preference-writes.md) | L | 11, 73 |
| 80 | [Measure Library metadata and search cost](issues/80-measure-library-metadata-and-search-cost.md) (investigation) | S | 73 |
| 81 | [Measure poster memory and cache reuse](issues/81-measure-poster-memory-and-cache-reuse.md) (investigation) | S | 73 |
| 82 | [Assess paging without weakening Search](issues/82-assess-paging-without-weakening-search.md) (investigation) | M | 80 |
| 83 | [Verify performance with comparable workloads](issues/83-verify-performance-with-comparable-workloads.md) | V | 74, 75, 76, 77, 78, 79, 80, 81, 82 |

### Phase 8 — Settings, component boundaries and updater recovery

Finish narrow ownership migrations and verify recoverability. Keep downloaded code untrusted until existing checks pass. Avoid replacing one catch-all abstraction with another.

| # | Ticket | Model | Blocked by |
| --- | --- | --- | --- |
| 84 | [Apply changed playback settings from one place](issues/84-apply-changed-playback-settings-from-one-place.md) | M | 79, 83 |
| 85 | [Consolidate appearance and browsing effects](issues/85-consolidate-appearance-and-browsing-effects.md) | S | 84 |
| 86 | [Move the Up Next card into the component layer](issues/86-move-the-up-next-card-into-the-component-layer.md) | S | 83 |
| 87 | [Centralize playback error presentation](issues/87-centralize-playback-error-presentation.md) | S | 83 |
| 88 | [Ignore dependency mirrors when checking for updates](issues/88-ignore-dependency-mirrors-when-checking-for-updates.md) | M | 83 |
| 89 | [Keep the macOS app launchable through interruption](issues/89-keep-the-macos-app-launchable-through-interruption.md) | L | 83 |
| 90 | [Bound Jellyfin metadata response memory](issues/90-bound-jellyfin-metadata-response-memory.md) | M | 83 |
| 91 | [Bound update downloads and release notes](issues/91-bound-update-downloads-and-release-notes.md) | M | 83 |
| 92 | [Reconcile the existing signed-release decision](issues/92-reconcile-the-existing-signed-release-decision.md) (investigation) | S | 83 |
| 93 | [Assess whether Settings needs a schema redesign](issues/93-assess-whether-settings-needs-a-schema-redesign.md) (investigation) | M | 85 |
| 94 | [Verify settings consistency and update recovery](issues/94-verify-settings-consistency-and-update-recovery.md) | V | 84, 85, 86, 87, 88, 89, 90, 91, 92, 93 |

### Phase 9 — Product verification and deferred decisions

Make the evidence reproducible. Separate demonstrated issues, open product choices and unsupported platform claims before deciding whether to release.

| # | Ticket | Model | Blocked by |
| --- | --- | --- | --- |
| 95 | [Describe repeatable UI verification scenes](issues/95-describe-repeatable-ui-verification-scenes.md) (investigation) | S | 45, 59, 73, 94 |
| 96 | [Assess interface scaling and the need for visual redesign](issues/96-assess-interface-scaling-and-the-need-for-visual-redesign.md) (investigation) | M | 95 |
| 97 | [Assess optimistic mutation simplification](issues/97-assess-optimistic-mutation-simplification.md) (investigation) | M | 75, 94 |
| 98 | [Assess dependency maintenance separately](issues/98-assess-dependency-maintenance-separately.md) (investigation) | S | 07, 94 |
| 99 | [Decide release readiness across supported platforms](issues/99-decide-release-readiness-across-supported-platforms.md) | V | 07, 20, 34, 45, 59, 73, 83, 94, 95, 96, 97, 98 |
