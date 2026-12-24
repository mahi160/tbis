# Flatpak sandbox compiler fix and authorized release retry

**2026-12-17. Publication not yet verified. Ticket 07 baseline remains HOLD.**

## Latest result: compiler verified, AppStream still blocks release

[Run 50000626308](https://github.com/mahi160/tbis/actions/runs/50000626308) at `9551777` verified Rust 1.100.1 in the Flatpak build directory, compiled and installed the application, and reached export. AppStream composition failed with `file-read-error` for `io.github.mahi160.tbis` and `filters-but-no-output`; its detailed report was not retained. The prior `/app` placement let Flatpak debug processing damage the compiler’s LLVM shared library, even with a module-level exception (`73bcdc0`) because later modules still processed those files. `9551777` resolved that compiler failure by keeping the toolchain outside `/app`.

macOS and Windows passed; publication was skipped and `gh release view v0.12.1` returned release not found. The MetaInfo and SVG are both well-formed XML locally (`xmllint --noout`); that does not verify AppStream’s ability to load the installed launcher icon. No unchanged rerun started on this deterministic export error.

## Actual failure and authorization

Owner requested a release status check, then explicitly approved fixing the Flatpak toolchain and retrying. Reused actual attempt **2** of [release run 49850996384](https://github.com/mahi160/tbis/actions/runs/49850996384): prepare, macOS and Windows succeeded; Linux failed at **Build Flatpak**; publish was skipped; `gh release view v0.12.1` reported release not found.

Native Linux compilation/tests/strict Clippy succeeded before the sandbox build. Linux job 153657678033 logs distinguish the compilers:

```text
17:52:25 UTC: rustc 1.100.1, host x86_64-unknown-linux-gnu, LLVM 23.1.5
18:03:16 UTC: rustc 1.98.0, host x86_64-unknown-linux-gnu, LLVM 22.1.8
18:06:00 UTC: error[E0658]: use of unstable library feature `drop_guard`
/run/build/tbis/cargo-vendor/gpui-pre/src/app.rs:7:17
18:06:26 UTC: Process completed with exit code 1
```

Actual native Linux tests: **130 passed / 0 failed**, execution **30.04 s**. The host compiler pin correction worked; the independent SDK Rust extension was still too old. A simple retry of that unchanged sandbox could not fix the deterministic compiler error. No further Cargo dependency upgrade, nightly compiler, feature bootstrap or lint suppression was needed.

## Small root-cause packaging change

Worked only in clean release integration worktree `/tmp/tbis-07-release.WDaJfr/worktree`, starting at **80dadfec121e8efbaa544159e55d6e4eee81f7ef**. Original checkout and five dirty documentation files untouched.

Published **4ccc7dda7ec69133f4af11657fb5cef9232b0309**, `fix(flatpak): pin the sandbox Rust compiler to 1.100.1`, changing five files:

- `packaging/flatpak/io.github.mahi160.tbis.yml`: replace the moving SDK Rust extension with a first, build-only `rust-toolchain` module. Its official x86-64 Linux Rust **1.100.1** archive is SHA-256 pinned. Install only rustc/cargo/target standard library into `/app/rust-toolchain`; verify compiler version; use its bin directory for the tbis module. Module `cleanup: ['*']` removes the build toolchain before export.
- `.github/workflows/release.yml` and `.github/workflows/flatpak-candidate.yml`: stop provisioning the unused Rust SDK extension; retain Freedesktop runtime/SDK 26.08.
- `scripts/build-flatpak-candidate.sh`: record only the runtime/SDK refs actually installed; compiler URL/digest are pinned in the manifest at the recorded source revision.
- `docs/linux-flatpak-candidate.md`: align local build prerequisites and explain the pinned, cleaned-up compiler.

**Unchanged:** Cargo.toml/Cargo.lock versus original prod aaf9b79, runtime/SDK series, Flatpak permissions, libass/libplacebo/libmpv source pins, locked offline Cargo build and all-platform publication dependency gate. No app Rust edits, account access, local software installation or runtime profiling in this follow-up.

## Authoritative API/source verification

- Flatpak docs retrieved via Context7 `/flatpak/flatpak-docs`: [manifest cleanup](https://github.com/flatpak/flatpak-docs/blob/master/docs/manifests.rst), [archive sources](https://github.com/flatpak/flatpak-docs/blob/master/docs/module-sources.rst). Confirmed module-level `cleanup: ['*']` removes only that module's installed outputs, and archive sources validate SHA-256 with default strip-components=1.
- [Rust installer source](https://raw.githubusercontent.com/rust-lang/rust-installer/master/install-template.sh) confirms `--prefix`, `--components` and `--disable-ldconfig` options. An initial request using the wrong `src/` path returned 404; repository tree lookup located the root-level file. No invented installer flags retained.
- [Official Rust archive checksum](https://static.rust-lang.org/dist/rust-1.100.1-x86_64-unknown-linux-gnu.tar.xz.sha256) fetched successfully:

```text
cf0d1dc00dbccc0bc63ec0bdb3da8bafe3e969cb3fbfa36dc5e6205467a50fea  rust-1.100.1-x86_64-unknown-linux-gnu.tar.xz
```

No compiler installed or executed on the local Mac. Actual sandbox archive download/checksum verification, installation, compilation and cleanup remain CI responsibilities; static/API evidence is not claimed as native execution.

## Checks actually run

All passed:

```sh
actionlint .github/workflows/release.yml .github/workflows/flatpak-candidate.yml
sh -n scripts/build-flatpak-candidate.sh
git diff --check
git diff --exit-code aaf9b79 -- Cargo.toml Cargo.lock
```

Parsed-YAML assertions passed for: compiler-first module order, module cleanup, exact compiler URL/digest, tbis compiler PATH, preserved `cargo build --release --locked --offline`, and publish depending on prepare/macOS/Windows/Linux. Compared parsed old/new runtime, SDK, finish-args and libass/libplacebo/libmpv module structures: unchanged. Complete five-file diff reviewed before commit. No unrelated native macOS Cargo batch repeated for packaging-only changes; prior checks remain revision-scoped evidence.

Authorized `git add` of only those five files, commit, and non-force `git push origin HEAD:prod` all succeeded. No manual tag, public asset upload, force push or publication bypass. Worktree clean afterward; original dirty files preserved.

## Retry status

[New release run **49973250454**](https://github.com/mahi160/tbis/actions/runs/49973250454), head **4ccc7dda7ec69133f4af11657fb5cef9232b0309**, was **in progress** at **2026-12-17 04:08:40 UTC**. It runs the existing prepared-revision/all-platform gate before atomic refs and public assets. Source revision changed, so a new gated run was started by the authorized prod push rather than reusing artifacts from a different prepared revision.

**Do not claim Flatpak success, v0.12.1 publication, artifact availability or Homebrew update until actual run/release evidence confirms them.** No separate candidate dispatch or extra release rerun requested.

Ticket 07's runtime timing/fixture hold remains unchanged; the release exception does not fabricate a baseline pass or start Phase 2.
