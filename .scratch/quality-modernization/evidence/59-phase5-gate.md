# Phase 5 gate (ticket 59)

## Decision

**PASS on macOS, with the gaps listed below.** Tickets 46 and 48–58 pass. Ticket 47 passes on its unit test only: the server had no Next Up items.

## What was checked

Revision `6f79970` plus the uncommitted Phase 5 changes. macOS 27.2.1, release build, isolated `HOME`, the real Jellyfin server behind a loopback proxy that delayed or failed chosen requests and refused writes. Behavior was judged from window captures and the proxy's request log.

Checks on the final tree: `cargo fmt --all -- --check`, `cargo clippy --release --all-targets --locked -- -D warnings`, `cargo test --release --locked` (127 passed) and `cargo build --release --locked`.

| Ticket | Observed |
| --- | --- |
| 46 | Continue Watching was usable in the first capture, about 4 s after launch, with the hero's lists held for 25 s. |
| 47 | Unit test only (`rows_leave_out_what_continue_watching_shows_in_server_order`). |
| 48 | Simple layout: a failed Series row kept Movies usable; no Library requests were sent. |
| 49 | A failed Library showed its own error while the others loaded. Switching to Simple with rows still in flight: none appeared afterwards. |
| 50 | Two clicks on a slow failing Retry sent one request. A successful retry sent only that request and kept another row's paged position. Retrying failed discovery sent discovery, then the rows. |
| 51 | With every detail lookup held for 20 s, the hero had art, logo, facts, Play and More info; the overview arrived later. |
| 52 | Pause survived pointer exit and manual selection; Resume waited a full interval. No control with one slide. |
| 53 | Focus on Play or More info held the slide; leaving resumed. With reduced motion: no rotation, no pause control, manual selection worked. |
| 54 | A hidden Home and an inactive window did not advance over 12 s. |
| 55 | A failed sort kept the old order and saved nothing; Retry committed and saved it. Of two quick changes only the last applied. |
| 56 | A failed lookup kept the tabs and the picked Library; Retry cleared the error. A successful lookup without that Library fell back to All. |
| 57 | With the tabs half scrolled off, a new season started at its first Episode. |
| 58 | Failed Series and season loads each offered Retry; the season stayed selected and no write was attempted. |

Also checked: the 800 × 560 window (Simple rows, one-slide hero, "Featured" errors), and a hero with no artwork.

## Gaps

- No Next Up data, so ticket 47's row was never seen live.
- Reduced motion came from a temporary build calling `set_reduce_motion(true)`, not the macOS switch. The app reads that switch at launch only.
- Only the default theme was viewed.
- A failed refresh that keeps a Home row's old cards was not exercised live (the Movies page case was).
- An older season or Series response arriving late was not forced.
- Windows and Linux/Flatpak app runs were not done (deferred by the owner).

## Open choices

- The hero's dots and side slides are not keyboard-focusable, as before, so a keyboard user cannot pick a slide.
- A hero with no artwork shows the placeholder mark behind the title, as before.
- A text-only Retry button dims while retrying but shows no spinner, as before.

## Test incident

A misclick started playback once. The proxy was forwarding the video `GET`; it was changed to refuse `/Videos` and `/Audio`. No write request had been sent, so watch state did not change.
