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
