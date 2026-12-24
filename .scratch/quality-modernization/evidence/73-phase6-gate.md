# Phase 6 gate (ticket 73): HOLD

Not run: the Mac's screen was locked, and the run was postponed. No Phase 6 behavior has been tried in the running app.

## Passed on the uncommitted `quality-phase-6` tree (macOS 27.2.1)

- `cargo fmt --all -- --check`
- `cargo clippy --release --all-targets --locked -- -D warnings`
- `cargo test --release --locked`: 130 passed
- `cargo build --release --locked`

## To check live

- Keyboard only: Settings sidebar, Library grid (arrows, scrolling to unmounted rows, resize, Back), Home rows and both card actions, Series and Search Episode rows, Search results (Tab in, Up out, Back), Hero dots.
- Pointer and keyboard: full-title reveal on cut-off cards.
- Player: Space and Enter on each focused control, Tab raising hidden controls, Escape, menus returning focus to the video.
- PiP: seeking with the main window resized, Return to Player button.
- All four themes, for focus visibility.
- Home row layout, unchanged in intent though the scroll strip now sits inside a focus wrapper.

## Owner exception

The owner chose to move on to Phase 7 without the live run. The gate is not passed: every item above stays open, owned by the owner, and can be covered by a later gate or ticket 83.
