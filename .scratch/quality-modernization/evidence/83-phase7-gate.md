# Phase 7 gate (ticket 83): HOLD

No live run and no measurement. Static checks only, on `quality-phase-7` (macOS 27.2.1).

## Passed

- `cargo fmt --all -- --check`
- `cargo clippy --release --all-targets --locked -- -D warnings`
- `cargo test --release --locked`: 133 passed, including writes staying ordered on a slow disk, a signed-out session not coming back, a stuck disk timing out, and row windowing
- `cargo build --release --locked`

## By ticket

| Ticket | Decision | Open |
| --- | --- | --- |
| 74, 75, 76, 77 | Hold | Behavior and cost on screen |
| 78 | Hold | Long-season scrolling, focus and hover; layout cost never measured |
| 79 | Hold | Quit and logout in the running app; save-failure notification |
| 80, 81 | Hold | Protocols written, no measurements |
| 82 | Defer | Paging and cache changes wait for 80 and 81 |

## Owner exception

The owner chose to move on without a live run. The gate is not passed; the open items stay with the owner.

## Measured later: ticket 80, without the screen

`main` at `99540e7`, release build, macOS 27.2.1, Jellyfin 12.2.0 over plain HTTP by host name, one network, `curl` with the grid's query (merged Libraries, sort Name), 10 runs. The server's cache could not be reset.

| Kind | Items | Body | Time, median (max) | With compression asked for |
| --- | --- | --- | --- | --- |
| Movie | 656 | 530 KB (807 B per item) | 902–1058 ms over two passes (1904) | 135 KB, 676 ms |
| Series | 43 | 36 KB | 316–345 ms (367) | 9 KB, 311 ms |

Decode, name index and a Search needle that matches nothing, median of 9 runs on those bodies. Repeated items make the larger sizes, which are **synthetic**:

| Items | Decode (off the UI thread) | Index (off) | Search (UI thread, per keystroke) |
| --- | --- | --- | --- |
| 656 | 1.0 ms | 0.02 ms | 0.02 ms |
| 10,000 synthetic | 18 ms | 1.1 ms | 0.3 ms |
| 50,000 synthetic | 87 ms | 5.4 ms | 1.3 ms |

Reading:

- At these sizes the network is the cost. Decode and search give no reason to page (82).
- The app did not ask for compression and this server offers it: a quarter of the bytes for Movies. It asks for gzip now; its client got compressed replies from this server and unpacked them to the uncompressed size. The limits count unpacked bytes. No new timing was taken in the app.
- At 807 B per item, a 32 MB cap on the Library response would stop near 40,000 items. A cap on it (90) needs to be far higher than the metadata one.
- Unavailable: a real Library above 656 items, watch history size, retained memory and refresh-to-poster time (both need the screen, as does 81).

The gate stays **HOLD**.

## Measured later: tickets 80 and 81, on screen

macOS, release build, 1200 × 800 window, the Movies grid of a real server, after 0.13.0.

**Fault found and fixed.** Posters in lazily built rows (Library, Search, Home) went to gpui's own cache: fetched twice and never freed. `image_cache` attaches only for layout and paint, and these rows are built in prepaint. `cached_images` replaces it, with a test that failed before.

| Capture point | Memory before | Memory after |
| --- | --- | --- |
| First grid | 639 MB | 593 MB |
| At item ~400 | 1132 MB | 817 MB |
| Back at top | 1238 MB | 815 MB |
| Home | 1289 MB | 862 MB |
| Movies again | 1240 MB | 816 MB |

- Repeated image downloads while scrolling: 305 before, 0 after.
- First grid, three fresh runs: 17 image requests each, finished in about 1.2 s; the grid response arrived compressed (136 KB).
- Scrolled Series peaked at 747 MB and scrolled Home at 869 MB, with no repeats.
- The cache limit (200) is unchanged and memory does not fall on leaving the tab (81's first signal for a change): most of what stays is cached posters, held once on the heap and once as graphics memory.

**Posters narrowed, 400 to 340 px.** gpui packs images into 1024 x 1024 texture pages: two posters fit at 400 x 600, six at 340 x 510. 340 px still covers the widest card at 2x. Same scroll, one run each:

| Capture point | 400 px | 340 px |
| --- | --- | --- |
| Home after launch | 567 MB | 477 MB |
| First grid | 596 MB | 485 MB |
| Scrolled down | 974 MB | 695 MB |
| Peak | 1048 MB | 744 MB |

This run scrolled less far than the one above, so compare only within a table. Posters looked no softer on screen.
