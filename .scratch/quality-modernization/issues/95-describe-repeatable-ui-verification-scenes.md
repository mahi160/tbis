# 95: Describe repeatable UI verification scenes

**What to build:** A second tester can reproduce each important browsing and playback state without using the owner’s account.

**Phase:** 9 — Product verification and deferred decisions  
**Model:** S — Luna / Haiku  
**Type:** Investigation only  
**Status:** done

**Blocked by:** [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md), [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md), [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md), [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md)

## Scope

Record the recipe and sanitized fixture requirements in this ticket. Prefer available development tools; no production debug modes, new dependencies or private media.

## Acceptance criteria

- [ ] List actions, starting data and expected visible state for empty, populated, loading, partial failure, retry, missing art, long text and a large season.
- [ ] Include buffering, fatal and recoverable player errors, PiP, theme, viewport and focus state. State which scenarios require hardware.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [99: Decide release readiness across supported platforms](99-decide-release-readiness-across-supported-platforms.md) owns execution and any measurements.

## Findings

A recipe written from the code; no scene below has been run from it.

**Setup.** A disposable Jellyfin server with generated clips (ffmpeg test sources), never the owner's account or media. Run `target/release/tbis` with a throwaway `HOME`; it uses `tbis-dev` data. For delay and failure scenes, put a loopback proxy between them that can hold or fail one request.

**Fixtures:** two movie Libraries and one TV Library; 450 movies (some without any image); one series with a 200-Episode season, one with Specials only; one title and one overview over 200 characters; one film with a mostly white backdrop; a text and an image subtitle; a clip with intro and credits segments.

| Scene | Action | Expected |
| --- | --- | --- |
| Empty server | Open Home | "No movies or series on this server yet" |
| Empty season | Open it | "No episodes" |
| Populated | Open Home, Movies, TV | Rows and grids with posters; no status text |
| Loading | Proxy holds `/Items` 10 s | Skeletons; on Home, finished rows appear without waiting |
| Partial failure | Proxy fails one Home row | "Could not load: …" for that row only, with Retry |
| Retry | Restore the proxy, press Retry | The row fills; other rows do not move |
| Server unreachable | Stop the proxy, open a page | "Can't reach the server…" |
| Missing art | Open the image-less movies | Placeholder mark; titles readable |
| Long text | Open the long title; hover and focus its card | Cut with an ellipsis on the card; full title revealed |
| Large season | Open 200 Episodes; scroll, arrow to the end, go back | No blank rows; focus stays; position restored |
| Bright art | Show the white backdrop in the Hero | Title, facts and overview legible (see 96) |
| Search | Type 1 character, then a miss | "Type at least 2 characters", then "No matches for …" |
| Buffering | Proxy holds the stream | Spinner; controls respond |
| Recoverable error | Proxy fails the stream | Error panel with Retry and Go back |
| Fatal renderer error | **Cannot be forced from outside**; needs a fault build | Go back only |
| Up Next, skip | Play into credits and an intro | Card with countdown, Play now and Cancel; Skip buttons |
| PiP | Toggle, seek, resize the main window, return | **macOS hardware only**; one seek bar, "Return to Player" |
| Focus | Repeat browsing and Player scenes by keyboard | Focus ring visible; Back returns it |
| Theme, viewport | Key scenes in all 4 themes at 800×560 and 1200×800 | No clipping; focus and text visible |

**Needs hardware:** PiP, media keys and Now Playing, HDR/Atmos, hardware decoding, Windows SMTC and cursor hiding, Linux MPRIS.
