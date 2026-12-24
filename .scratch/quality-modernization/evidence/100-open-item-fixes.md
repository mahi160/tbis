# Open items from the gate records

On `quality-fixes`, on top of the `origin/prod` merge. The table lists automated tests; the live run that followed is recorded below. No gate changes from hold to pass here.

## Fixed

| Record | Item | Test |
| --- | --- | --- |
| 20 (09) | Searches left by an older logout are dropped at load | yes |
| 20 (12) | A redirecting `http` address is refused before the password is sent | yes |
| 20 (14), 99 (90) | Artwork, scrub tiles and subtitle files fetched with `Api::bytes` are capped at 32 MB | added later |
| 20 (16) | A file changed or unreadable since it was read is not saved over; Retry replaces a changed one | yes, the save function |
| 34 (2) | Launch no longer aborts when `config.json` fails to load | added later |
| 34 (3) | Sleep inhibition and Now Playing follow notifications, not `render` | added later, sleep only |
| 34 (6) | A PiP playback error returns the video to the main window | no |
| 45 | `ces`/`cs` and other unoffered languages match across forms | yes |
| 59 | Reduced motion is read again on window activation | no |
| 59 | Keyboard focus on a Hero dot pauses rotation; no placeholder mark behind the title | no |
| 96, 99 | Hero text stays at 4.5:1 or better over white art, by calculation | yes |
| 97 | Toggles go out in click order across pages | yes, the queue |
| 98, 99 | `rust-toolchain.toml` pins 1.100.1 | Linux and Windows CI |
| 99 | `home.rs` split: the Hero is in `home/hero.rs` | existing |
| merge | A blank playback session is treated as none again | yes |
| audit | A reload with the same films keeps the Hero countdown | added later |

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

Found and fixed in the run. Each now has a test in `src/player/tests.rs` (added afterwards) that fails without its fix:

| Fault | Cause |
| --- | --- |
| Left/Right in an open menu also sought (ticket 70) | the menu passes them on when it has no submenu to move to |
| Space and Enter did nothing after clicking the timeline or volume | gpui-kit 0.12 sliders take focus on click |
| After Autoplay with a menu open, the controls never hid | the menu went away without reporting that it closed |

## After the stack was merged

- #3 to #9 merged into `main` at `99540e7`, which has the same tree as `quality-fixes`.
- CI on `99540e7`: the Linux workflow passes; the Windows workflow passes tests, Clippy, bundle, import gate and self-test, and uploads the zip. Neither app has been run.
- Updater against the real releases, from a test binary inside a throwaway `.app` with its version set to 0.11.0 (temporary, not kept): `check` picked 0.12.0, and `install` downloaded it, matched its SHA-256 and swapped it in. The result passed `codesign --verify` and no staging folder was left. Relaunch, the Settings buttons and an update from an installed older release were not tried.

The tests marked "added later" each fail with their fix disabled. The one for 34 (3) builds the Player in a window that never draws it, as a minimized one doesn't.

## Changed by `prod`, intent still met

- 21: a capped request opens the static file only when the server allows Direct Play.
- 22: an offer for another media source is an error, not a fallback.

## Live run after 0.13.0

Worked: Quick Connect; a failed preference save (reported, file untouched); reset all settings; intro skip (server reply faked); media key pause and resume; audio language matching; search errors with per-section Retry; quit during playback while the server held the "stopped" report for 20 s (app gone in under 1 s, report delivered).

Two faults found and fixed, each with a test:

- With a subtitle file numbered ahead of the embedded tracks, a track picked in a conversion came back as its neighbour in Original quality. Jellyfin counts the files beside the video and mpv does not. About 290 films and episodes on the test server have that numbering.
- A conversion asked for no audio track, so it played the server's default whatever had been picked or preferred.

Then the two limits that run left, each checked on screen:

- A film's VobSub track with no canvas size was drawn off screen by the server's conversion. For an HD film the player now fetches such a track itself, writes the 1080p canvas into its header and loads that copy, so it shows centred under a bitrate cap. The copy is deleted when the player closes. 3 of 210 films and episodes with VobSub on the test server declare no size.
- A conversion holds one audio track, so the menu offered only that one. It now lists them all and a pick (menu or shortcut) reloads the stream.

## Still open

- **No automated test:** 34 (6), reduced motion, Hero dot focus.
- **Not tried live:** asset cap, reduced motion, dropping logged-out searches, Hero with no art, countdown after a reload, the system's Now Playing panel, subtitle shortcuts in a conversion, saves during a long operation.
- **Needs a platform:** Linux and Windows app runs (deferred); a real update from an installed release, with relaunch, on macOS and Windows.
- **Measurements:** 80 and 81 are recorded in 83. Paging (82) has not been decided from them. Posters loaded by `img()` are uncapped.
- **Owner's calls, made after 0.13.0:**
  - Signing key (92): set up.
  - Legacy track memory (10): fixed. The ownerless map of older versions is no longer read and goes at the next save. Picks that 0.12.0 or 0.13.0 already moved to an account stay, since they can't be told apart.
  - Left as they are: silent refused second launch (11), until Windows and Linux are tried; no cap on Library and history responses (90); disks without atomic swap (89); xattrs, ACLs and hard links on `mpv.conf` (17).
