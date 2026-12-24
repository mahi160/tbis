# Open items from the gate records

On `quality-fixes`, on top of the `origin/prod` merge. The table lists automated tests; the live run that followed is recorded below. No gate changes from hold to pass here.

## Fixed

| Record | Item | Test |
| --- | --- | --- |
| 20 (09) | Searches left by an older logout are dropped at load | yes |
| 20 (12) | A redirecting `http` address is refused before the password is sent | yes |
| 20 (14), 99 (90) | Artwork, scrub tiles and subtitle files fetched with `Api::bytes` are capped at 32 MB | no |
| 20 (16) | A file changed or unreadable since it was read is not saved over; Retry replaces a changed one | yes, the save function |
| 34 (2) | Launch no longer aborts when `config.json` fails to load | no |
| 34 (3) | Sleep inhibition and Now Playing follow notifications, not `render` | no |
| 34 (6) | A PiP playback error returns the video to the main window | no |
| 45 | `ces`/`cs` and other unoffered languages match across forms | yes |
| 59 | Reduced motion is read again on window activation | no |
| 59 | Keyboard focus on a Hero dot pauses rotation; no placeholder mark behind the title | no |
| 96, 99 | Hero text stays at 4.5:1 or better over white art, by calculation | yes |
| 97 | Toggles go out in click order across pages | yes, the queue |
| 98, 99 | `rust-toolchain.toml` pins 1.100.1 | CI not run |
| 99 | `home.rs` split: the Hero is in `home/hero.rs` | existing |
| merge | A blank playback session is treated as none again | yes |
| audit | A reload with the same films keeps the Hero countdown | no |

Already fixed before this pass: 34 (4) Progress during an error, 34 (5) encoder delete at quit, 59 text-only Retry spinner (gpui-component 0.12), the Movies sort label (20, ticket 19), the `block` notice (98).

## Live run

macOS, release build, isolated `HOME`, real server behind a loopback proxy that answered playback reports and watched marks itself, so the account was not changed.

Confirmed:

- 34 (2): launch with an unloadable `config.json` shows a notification and leaves the file alone.
- 34 (3): with the main window minimized, pausing in PiP releases the sleep assertions and resuming takes them again.
- 34 (6): a stream cut with the main window minimized closes PiP and shows the error there; Retry resumes at the kept position.
- 12: a redirecting address got no sign-in POST, and the form says the password was not sent.
- 16: an outside change to `mpv.conf` is not saved over; Retry replaces it.
- 97: with delayed responses, the second toggle was sent after the first finished.
- Hero: text readable at the default and minimum widths; a clicked dot keeps rotating, a keyboard-focused one holds.
- Phase 6 keyboard: Home rows, Library grid (focus kept after Back and a resize), Search (into results, Back restores), Episode rows, full-title reveal, Settings sidebar, focus ring in all four themes.
- Player: PiP controls and Return to Player, Up Next and Autoplay, theme persisting across a restart.

Found and fixed in the run, none with an automated test:

| Fault | Cause |
| --- | --- |
| Left/Right in an open menu also sought (ticket 70) | the menu passes them on when it has no submenu to move to |
| Space and Enter did nothing after clicking the timeline or volume | gpui-kit 0.12 sliders take focus on click |
| After Autoplay with a menu open, the controls never hid | the menu went away without reporting that it closed |

## Changed by `prod`, intent still met

- 21: a capped request opens the static file only when the server allows Direct Play.
- 22: an offer for another media source is an error, not a fallback.

## Still open

- **Not tried live:** asset cap, reduced motion, dropping logged-out searches, language matching, Hero with no art, countdown after a reload, Now Playing and media keys, Quick Connect, segment skip, search failure, subtitle burn-in and transcode sidecars, long-operation saves and save failures.
- **Needs a platform:** Windows build of the merged tree; Linux and Windows app runs (deferred); a real update install on macOS and Windows.
- **Needs measurements:** 80, 81, and with them paging (82) and the uncapped Library and history responses (90). Posters loaded by `img()` are also uncapped.
- **Owner's calls:** signing key (92); disks without atomic swap (89); silent refused second launch (11); legacy track memory (10); xattrs, ACLs and hard links on `mpv.conf` (17).
