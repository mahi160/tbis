# 22: Carry the selected media source through playback

**What to build:** When negotiation selects another source, playback and reports consistently refer to it.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [21: Honor Direct Stream negotiation](21-honor-direct-stream-negotiation.md)

## Scope

Trace alternate source selection through load, reporting and dependent subtitle or tile requests. Reject an incompatible fallback rather than mixing metadata.

## Acceptance criteria

- [x] A second offered source is used consistently even when it is not first.
- [x] Original-source playback still works and sidecars belong to the selected source.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/jellyfin/api.rs`, `src/jellyfin/types.rs`).

- Before: a capped play whose PlaybackInfo response lacked the requested source used the first returned one, while the static URL, reports, subtitles, tiles and tags kept the item's first source.
- Now: `PlaybackItem` carries the selected source, and `media_source_id()`, the static URL, Start/Progress/Stopped, sidecar URLs and stream indexes, trickplay and the Player's media tags all follow it.
- Selection: the requested source if returned; otherwise the first returned source that the item detail also lists. If none is listed, the load fails with "Server offered no way to play this item" (no stream, no reports).
- `MediaStream` is merged into `StreamInfo`, so a source's streams can supply its tags. A stream without `Index` now parses as 0 instead of failing the item.

Evidence (source inspection): `GetPlaybackInfo` in jellyfin v10.10.7 `MediaInfoHelper.cs` returns only the requested `MediaSourceId`, or no source. So that version never selects another one; the fallback path needs a controlled response. Other versions were not checked for this.

Uncertainty:

- A returned requested source that cannot be played under the cap still errors, even if the response also lists a playable one. Choosing another version there would be new product policy.
- Chapters, intro/credits segments, resume position and remembered tracks stay keyed by item ID, not by source.
- Missing `PlaySessionId` is left to [23](23-reject-missing-encoder-session-identifiers.md).

Gate 34 scenarios, with an item whose detail lists sources A (first) and B, each with its own sidecar subtitle indexes, trickplay and format:

1. Capped, response is B only, direct play: static URL, Start, Progress and Stopped name B; sidecar URLs and indexes, scrub tiles and top-bar tags are B's.
2. Same with a `TranscodingUrl` route: server URL opens; reports, sidecars, tiles and tags are B's; Stopped still deletes the encoding.
3. Response lists B then A: A, the requested source, is used.
4. Response lists an unknown source then B: B is used. Unknown source only: visible load error, no stream request, no reports.
5. Uncapped, and capped with A returned: playback, reports, sidecars, tiles and tags are A's.
6. Playing B, switch the cap to Original: the old play's Stopped names B; the new play uses A throughout.
