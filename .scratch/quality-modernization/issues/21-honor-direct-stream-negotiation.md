# 21: Honor Direct Stream negotiation

**What to build:** A capped request never opens the unchanged static file solely because Direct Stream is supported.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md)

## Scope

Check actual PlaybackInfo fixtures. Distinguish direct play, server-provided remux and conversion routes; do not invent missing URLs. Keep uncapped behavior.

## Acceptance criteria

- [x] Direct-play-only, stream-only and conversion-only responses open compatible routes or return a clear unsupported-route error.
- [x] Reported play method matches the selected route; a static fallback cannot bypass the cap.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/jellyfin/api.rs`, `src/jellyfin/types.rs`, `src/player/controls.rs`). Capped requests only; uncapped still opens the static file as `DirectPlay`.

| `SupportsDirectPlay` | `SupportsDirectStream` | `TranscodingUrl` | Opens | `PlayMethod` / info overlay |
| --- | --- | --- | --- | --- |
| true | any | any | static file | `DirectPlay` / Direct play |
| false | true | present | server URL | `DirectStream` / Direct stream |
| false | false | present | server URL | `Transcode` / Transcode |
| false | any | absent | nothing | error: "Server can't stream this item under the bitrate cap" |

Both server-URL routes keep the server's `PlaySessionId` and delete the active encoding on Stopped.

Evidence (source inspection, not a live response; the repository had no PlaybackInfo fixtures): `Jellyfin.Api/Helpers/MediaInfoHelper.cs` in jellyfin v10.9.11, v10.10.7, v10.11.0 and master disables static Direct Stream (`EnableDirectStream = false`) and delivers a remux or conversion as `TranscodingUrl`. `MediaSourceInfo` in v10.10.7 and master has no other stream URL. jellyfin-web `release-10.10.z` reports `Transcode` for a `TranscodingUrl` route.

Uncertainty:

- In the checked versions, the normal negotiation path sets `SupportsDirectStream` without `SupportsDirectPlay` on no route, so the old fallback is a closed gap, not a reproduced bypass. The `DirectStream` row is likewise not expected from those versions; a stream-copy remux there reports `Transcode`.
- Left to their tickets: a different returned source ID ([22](22-carry-the-selected-media-source-through-playback.md)); a missing `PlaySessionId` still becomes an empty string ([23](23-reject-missing-encoder-session-identifiers.md)).

Gate 34 scenarios, with controlled PlaybackInfo responses:

1. Each table row: opened URL, `PlayMethod` on Start, Progress and Stopped, and the info overlay label.
2. Stream-only without a URL: visible load error, no static request, no playback reports.
3. Remux and conversion: Stopped is followed by `DELETE /Videos/ActiveEncodings` with the server's session. Direct play sends no delete.
4. No cap: no PlaybackInfo request, static file, `DirectPlay`.
5. Where a supported server is available: capped below and above the source bitrate; capture the `SupportsDirect*` flags and URL presence, with tokens removed.
