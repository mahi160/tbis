# 99: Decide release readiness across supported platforms

**What to build:** Deliver a release decision backed by the combined application behavior, not just green unit tests.

**Phase:** 9 — Product verification and deferred decisions  
**Model:** V — Phase verifier, with native tester where required  
**Type:** Verification gate  
**Status:** hold

**Blocked by:**
- [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)
- [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md)
- [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md)
- [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md)
- [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md)
- [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md)
- [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md)
- [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md)
- [95: Describe repeatable UI verification scenes](95-describe-repeatable-ui-verification-scenes.md)
- [96: Assess interface scaling and the need for visual redesign](96-assess-interface-scaling-and-the-need-for-visual-redesign.md)
- [97: Assess optimistic mutation simplification](97-assess-optimistic-mutation-simplification.md)
- [98: Assess dependency maintenance separately](98-assess-dependency-maintenance-separately.md)

## Scope

Review phase evidence and rerun the final integrated suite. Use the repeatable scenes, fill missing visual comparisons and distinguish supported native behavior from candidate builds. No release or publication.

## Acceptance criteria

- [ ] Record macOS, Windows and Linux evidence separately for compilation, packaging, login, switching, navigation, playback, native surfaces, settings and updates. Mark unsupported or unavailable cases explicitly.
- [ ] Compare baseline performance and visual evidence. Review changed ownership boundaries, new dependencies and any source file crossing 1,000 lines. Give release, hold or conditional recommendation with blockers, owners and deferred decisions.
- [ ] Record a pass or hold decision against every phase ticket, including unavailable native checks and the owner of each open risk.

## Verification protocol

Review the combined phase diff and the acceptance lists of all phase tickets. Add or complete the smallest behavior regressions that cover the changed risks, then run one integrated check batch per the [phase protocol](../PLAN.md#phase-protocol). Fix or return failures to their owner and rerun only the affected checks. Record commands, host, revision, results and unverified cases here. Do not mark the gate passed on missing required evidence.

## Evidence and decision

**HOLD.** Do not release: no live run of Phases 6–8, no Windows build, no measurements. [Evidence](../evidence/99-release-decision.md)
