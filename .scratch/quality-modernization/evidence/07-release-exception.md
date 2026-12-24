# Owner-authorized merge and release exception — 2026-12-16

**Latest operational follow-up (2026-12-17):** [Flatpak compiler fix and release retry](07-flatpak-toolchain-fix.md). Prior retry passed macOS/Windows/native Linux, failed Flatpak's older sandbox compiler, and did not publish. Owner authorized the pinned compiler fix; run 49973250454 is now active. Earlier statuses below are history, not current publication evidence.

**Ticket 07 remains HOLD for the incomplete runtime baseline.** Owner explicitly requested “merge the pr and release”; this authorizes the operational release exception, not a fabricated baseline pass or automatic Phase 2 eligibility.

## PR merge

Rechecked [PR #2](https://github.com/mahi160/tbis/pull/2): head ffca878, mergeable/CLEAN, all four PR/push checks successful. Merged with a guarded head SHA:

```sh
gh pr merge 2 --repo mahi160/tbis --merge --match-head-commit ffca878f6408d4a72242530cd47993a31fc7ea54
```

Confirmed **MERGED**, merge commit **604e348aea6ac27b0d8e845fb4ab4c141a3deba9**, merged at **16:33:23 UTC**.

## Production divergence and separately approved reconciliation

Read-only fetch found main's earlier base cfbaab6 is an ancestor of production, but prod has newer features/dependencies and an existing Linux Flatpak release path: prod **aaf9b794f1eb273ed752cb67c606dbc10c52be08**, app **0.12.0**, gpui-kit **0.12.0**, gpui-pre **0.3.15**. The original gate checkout used app 0.6.0/gpui-kit 0.8.0. Never replaced prod with that older tree or downgraded dependencies.

Prod's newer release workflow published the version before platform builds, conflicting with main's newly validated publish-after-checks workflow. Asked the owner; they explicitly approved reconciling main into prod while preserving newer app code, dependency versions and Linux packaging and requiring all platform builds/checks before publication.

Created a separate worktree **`/tmp/tbis-07-release.WDaJfr/worktree`**, branch **`release/ticket-07-integration`**, based on origin/prod. `git merge --no-commit --no-ff origin/main` merged app code cleanly and produced one conflict in release.yml. Resolved that workflow without touching the original checkout:

- Prepare only constructs a shared version/revision artifact; no refs/release published there.
- macOS tests/strict Clippy/bundle/GPL source archive retained.
- Windows reusable build/tests/strict Clippy/import gate/self-test unchanged.
- Linux native build/tests/strict Clippy added before the existing unchanged Flatpak tooling/runtime/SDK/build script path.
- All builders use the shared prepared revision. Platform artifacts are staged, not uploaded to a public release early.
- `publish.needs` is **[prepare, macos, windows, linux]**, no failure bypass; atomic prod/tag push and one release containing macOS, Windows, Linux and macOS source assets only after success. Existing Homebrew cask update follows publication.

Committed merge **9bbca7faedb847528a23e27fd313cf335ef359dd**, then non-force-pushed **HEAD:prod**. Both previous prod and merged main are ancestors. No original dirty documentation or private scratch files were published.

## Integration verification

Native tester used only the release worktree and existing prerequisites, with isolated build output:

```sh
export PKG_CONFIG_PATH="$(brew --prefix libarchive)/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
export CARGO_TARGET_DIR=/tmp/tbis-07-release.WDaJfr/target
cargo fmt --all -- --check
cargo clippy --release --all-targets --locked -- -D warnings
cargo test --release --locked
```

Tester reported **all exit 0**, actual app **0.12.0** compilation, **134 passed / 0 failed / 0 ignored**, no warnings in that batch. This is newer-prod native macOS integration evidence, not a rerun of the original 95-test gate or evidence that the old runtime baseline applies to this code.

Caller checks passed:

- `actionlint` on Linux/Release/Windows workflows.
- Parsed-YAML assertions: all platform publication dependencies; no `continue-on-error`/always bypass; no publishing/tagging/pushing in builders/prepare; strict macOS/Linux commands; all three platform artifact downloads.
- Re-executed retained `07-atomic-publication.py` against the reconciled workflow command in disposable repositories: success **0** with both refs/release marker; divergent rejection **1**, unsupported atomic **128**, neither reaches release marker. Actual command unchanged: `git push --atomic origin HEAD:prod "v$VERSION"`.
- Dependency diffs against original prod **Cargo.toml/Cargo.lock empty**; complete integration diff reviewed; whitespace check passed.
- `sh scripts/next-version.sh` predicted **0.12.1**. Prepared version/publication is controlled by the workflow, not a manual version/tag edit.

## First release attempt correctly blocked, compiler fix explicitly approved

[Release run **49849187485**](https://github.com/mahi160/tbis/actions/runs/49849187485) at 9bbca7f prepared successfully, but Linux build failed. Independent [Linux run **49849187185**](https://github.com/mahi160/tbis/actions/runs/49849187185) completed failure and supplied actual logs:

```text
error[E0658]: use of unstable library feature `drop_guard`
gpui-pre-0.3.15/src/app.rs:7:17: mem::{self, DropGuard}
error: could not compile `gpui-pre` (lib) due to 4 previous errors
Process completed with exit code 101
```

This is prod's existing dependency requiring a newer compiler than Linux's inherited Rust 1.99.1 pin, not a need to upgrade/downgrade Cargo dependencies or suppress warnings. The same newer-prod code passed on local Rust 1.100.1.

Owner explicitly approved **pinning both Linux workflow paths to Rust 1.100.1, cancelling the already-blocked release's remaining jobs and retrying**. Performed `gh run cancel 49849187485 --repo mahi160/tbis`; confirmed cancellation. No public v0.12.1 release had been observed; the publication job could not pass its Linux dependency.

Changed only compiler pins in `.github/workflows/linux.yml` and `.github/workflows/release.yml`, plus the matching README Linux setup command. Revalidated actionlint/whitespace and unchanged Cargo manifest/lockfile against original prod. Committed **80dadfec121e8efbaa544159e55d6e4eee81f7ef**, message `fix(ci): pin Linux Rust to the compiler required by current GPUI`, non-force-pushed **HEAD:prod**. No bypass, dependency-version change, manual tag or hand-uploaded release.

## Retry status — not a publication claim

[Release retry **49850996384**](https://github.com/mahi160/tbis/actions/runs/49850996384), head **80dadfec121e8efbaa544159e55d6e4eee81f7ef**; independent [Linux retry **49850996095**](https://github.com/mahi160/tbis/actions/runs/49850996095).

At **16:49:45 UTC**, Release was queued, Linux was in progress. **Release not yet verified published.** Do not claim v0.12.1 exists, that all native platform checks passed, that artifacts are available or that Homebrew was updated until actual run/release evidence confirms it. Any later observed status belongs below this record.

**Latest observation, 16:53:10 UTC:** release retry remains **queued**, with its prepare job queued (153609908531); independent native Linux retry is **in progress**. No further cancel/rerun/dispatch requested. Hosted runner availability is pending; no publication success claimed.

Original checkout remains on ticket-07-ci-evidence with the same five pre-existing dirty documentation files and untracked scratch backlog; its dependencies/app files untouched. Release worktree is clean after commits. No local app installation, credential reads, user-account mutations, profile cleanup, process termination or signing changes. Hosted setup/packaging runs under the separately approved release authorization.

The remaining baseline still requires owner/native macOS tester measurements. No Phase 2 work started.
