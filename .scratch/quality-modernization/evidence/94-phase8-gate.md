# Phase 8 gate (ticket 94): HOLD

No live run. Static checks and fixtures only, on the uncommitted `quality-phase-8` tree (macOS 27.2.1).

## Passed

- `cargo fmt --all -- --check`
- `cargo clippy --release --all-targets --locked -- -D warnings`
- `cargo test --release --locked`: 138 passed, including mirror and pre-release listings, ambiguous, unhashed and oversized assets, body limits with and without a declared length, digest mismatch, and a failed or interrupted bundle swap on temporary bundles, and search keeping its place when an older Settings page is dropped
- `cargo build --release --locked`
- The new release selection parsed the repository's real public listing (19 releases) and picked 0.12.0 for macOS and Windows (temporary test, not kept)

## By ticket

| Ticket | Decision | Open |
| --- | --- | --- |
| 84, 85 | Hold | Changed, reset and restarted preferences on screen; no automated test of the apply step |
| 86, 87 | Hold | Both overlays against the old appearance, in every theme |
| 88, 91 | Hold | A real update download and install |
| 89 | Hold | Swap and relaunch of a real installed bundle; a disk without swap support |
| 90 | Hold | Library and history responses unbounded until measured |
| 92 | Done | Signing waits on the owner's key |
| 93 | Done | Keep the settings model |

## Owner exception

The owner chose to move on without a live run. The gate is not passed; the open items stay with the owner.
