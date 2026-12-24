# 14: Authenticate scrub previews without URL tokens

**What to build:** Scrubbing still previews the right frame without putting credentials in image URLs or cache keys.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done ([gate](../evidence/20-phase2-gate.md): pass)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Reuse authenticated image bytes. Scope cached tiles to session, source, resolution and tile; ignore stale completions and bound retention.

## Acceptance criteria

- [x] Repeated movement within a tile reuses the image and a later item never displays an earlier tile.
- [x] No token appears in preview URLs, diagnostics or cache identity; missing tiles do not interrupt seeking.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

Blocker: 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

Traced: `trickplay_tile_url` put `api_key=<token>` in the query because `img(url)` sends no header. The URL was also the key of gpui's global asset cache, which kept every decoded sheet. The only caller is `trickplay_preview` in the Player's bottom chrome; PiP has no preview.

Changed:

- `src/jellyfin/images.rs`: the tile URL has no `api_key`.
- `src/player/scrub.rs` (new): `ScrubTiles` fetches a sheet with `Api::image_bytes` (session header), decodes it off the UI thread and keeps the 3 most recently asked for, loading ones included. The key is the token-free URL (server, item, media source, resolution, tile). Eviction and release free the texture; eviction also cancels a fetch still running.
- `src/player/playback.rs`: each `Playback` owns its own `ScrubTiles`, so a new item or reload starts empty, and the sheets belong to one Player and its one session.
- `src/player/controls/chrome.rs`, `src/components/video.rs`: `sprite_thumb` draws the decoded sheet, or an empty box while it is missing.

Limits and open questions:

- A failed fetch is logged once and not retried while its sheet is kept, so hovering does not repeat requests.
- A 401 on a tile now signs the user out, as it does for every other `Api` request. Before, the image just stayed blank.
- A redirect to another origin no longer gets credentials, so previews behind such a redirect stay empty.
- A decoded sheet of 10 × 10 thumbnails at 320 × 180 is about 23 MB, so 3 bound it near 70 MB.
- The response body size is not limited here.

Gate scenarios (nothing was compiled or run for this ticket, and no test was added):

1. Cargo batch. Add a test that `trickplay_tile_url` contains no token or `api_key`.
2. Against a controlled server: hovering and dragging within one tile sends one request, with the `Authorization` header and no token in the URL.
3. Drag across more than 3 tiles and back: the right frame shows each time, and memory does not keep growing.
4. Autoplay to the next item, and change the bitrate cap: the previous sheets never appear.
5. A server without a tile (404): the time label still follows the pointer, seeking works, one log line appears and it has no token.
6. Close the Player and log out during a fetch: no error or crash.
