# 34: Verify playback transitions and PiP teardown

**What to build:** Prove that server state and visible playback agree through replacement, cancellation and shutdown.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** V — Phase verifier, with native tester where required  
**Type:** Verification gate  
**Status:** ready-for-agent

**Blocked by:**
- [21: Honor Direct Stream negotiation](21-honor-direct-stream-negotiation.md)
- [22: Carry the selected media source through playback](22-carry-the-selected-media-source-through-playback.md)
- [23: Reject missing encoder session identifiers](23-reject-missing-encoder-session-identifiers.md)
- [24: Unify ordinary playback termination](24-unify-ordinary-playback-termination.md)
- [25: Use the same finalization decisions on quit](25-use-the-same-finalization-decisions-on-quit.md)
- [26: Release encoders cancelled before playback starts](26-release-encoders-cancelled-before-playback-starts.md)
- [27: Order reports across playback replacements](27-order-reports-across-playback-replacements.md)
- [28: Coalesce obsolete playback progress](28-coalesce-obsolete-playback-progress.md)
- [29: Protect resume position on premature termination](29-protect-resume-position-on-premature-termination.md)
- [30: Honor automatic segment skipping in PiP](30-honor-automatic-segment-skipping-in-pip.md)
- [31: Close PiP when authentication expires](31-close-pip-when-authentication-expires.md)
- [32: Allow native PiP closure after owner loss](32-allow-native-pip-closure-after-owner-loss.md)
- [33: Assess browsing while PiP continues](33-assess-browsing-while-pip-continues.md)

## Scope

Use controlled PlaybackInfo responses, a delayed reporting endpoint and actual supported media where available. Record session order without credentials.

## Acceptance criteria

- [ ] Cover route selection, alternate and missing IDs, early interruption, real completion, pause, Retry, rapid changes, buffering cancellation and quit.
- [ ] Exercise PiP skip, authentication expiry, owner loss and surface return. Separate simulated protocol evidence from observed playback.
- [ ] Record a pass or hold decision against every phase ticket, including unavailable native checks and the owner of each open risk.

## Verification protocol

Review the combined phase diff and the acceptance lists of all phase tickets. Add or complete the smallest behavior regressions that cover the changed risks, then run one integrated check batch per the [phase protocol](../PLAN.md#phase-protocol). Fix or return failures to their owner and rerun only the affected checks. Record commands, host, revision, results and unverified cases here. Do not mark the gate passed on missing required evidence.

## Evidence and decision

Pending. No checks recorded yet.
