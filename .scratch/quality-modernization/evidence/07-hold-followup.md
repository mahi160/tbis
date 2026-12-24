# Ticket 07 hold follow-up — 2026-12-16

**Later authorized execution:** [actual PR/native Linux and isolated guest baseline evidence](07-authorized-ci-baseline.md). Workflow publication was subsequently authorized: PR formatting passed; native build/90 tests passed; strict Clippy failed on three app errors. Matching isolated guest Home CPU/RSS measured, required timing/fixture coverage still incomplete. HOLD remains; sections below preserve earlier execution history.

## Decision

**HOLD remains.** 01/04/05/06 retain their recorded passes; 02/03/07 remain blocked. Passing macOS Cargo checks and disposable regressions were not rerun. No source, dependency or workflow changes; no provisioning, installation, dispatch, commit, push, tag or release.

HEAD rechecked: `cfbaab612c9669c4bf491722731713473ac67139`. `git status --short` and `git diff --stat` match the pre-existing seven-file tracked product diff (38 insertions, 6 deletions), plus untracked scratch backlog. Current workflow diff inspected; proposed fmt/Clippy changes remain local. Date probe: `2026-12-16T15:18:24Z`.

## Owner answers

- CI owner selected **one formatting job per workflow run**. Cross-event push/PR duplication is therefore not a blocker or authorization to change triggers. Actual Rust-only PR execution evidence is still required by ticket 02.
- Owner is **not sure** about a native Linux runner. No runner, provisioning or installation authorized.
- Owner offered to share a Jellyfin user. This is not yet an approved isolated authenticated session, approved capture scope or measured fixture. Requested an already-authenticated isolated tbis test session with read-only Home/Library approval and a decision on metrics-only versus safe titles/art. Asked not to paste credentials or replace/sign out a normal account. No account, token, password, server address or private titles were accessed or recorded. Runtime sample count remains **n=0** for every missing metric in the original evidence.

## Read-only GitHub evidence collected

Actual commands (all read-only):

```sh
gh run list --repo mahi160/tbis --workflow linux.yml --limit 15 --json databaseId,event,headSha,headBranch,status,conclusion,url
gh pr list --repo mahi160/tbis --state all --limit 10 --json number,state,headRefOid,url
gh run view 46576786233 --repo mahi160/tbis --json headSha,event,jobs,url
gh run view 46952880727 --repo mahi160/tbis --json headSha,event,jobs,url
gh run list --repo mahi160/tbis --workflow linux.yml --event pull_request --limit 30 --json databaseId,headSha,status,conclusion,url
gh run view 46576786233 --repo mahi160/tbis --log
```

Metadata queries succeeded. Nine Linux runs returned, all push events. Explicit pull_request query returned `[]`; this is bounded to that query, not proof that PR scheduling works or never occurred. One historical merged PR returned; it supplies no fmt-job evidence for the local changes.

Baseline log retrieval initially exited 1; a read-only retry succeeded (exit 0). Logs were filtered to runner/toolchain/commands/counts/warnings, not persisted wholesale.

### Existing native Linux baseline — partial evidence, not strict-lint acceptance

[Run 46576786233](https://github.com/mahi160/tbis/actions/runs/46576786233), [job 142401158081](https://github.com/mahi160/tbis/actions/runs/46576786233/job/142401158081), completed **2026-12-01**, exact current HEAD `cfbaab612c9669c4bf491722731713473ac67139`:

- Native hosted Ubuntu **24.04.5**, image ubuntu-24.04; rustc host **x86_64-unknown-linux-gnu**.
- `rustup toolchain install 1.99.1 --profile minimal` succeeded; Rust **1.99.1 (58cf8f9c3 2026-10-13)**. This invocation does **not** request Clippy.
- Native dependency step succeeded.
- `cargo build --release --locked`: passed; Cargo duration **6m 22s**.
- `cargo test --release --locked`: passed, **90 passed / 0 failed / 0 ignored / 0 measured / 0 filtered**, test execution **30.02 s**, test compilation/profile finish **8.75 s**.
- This is historical evidence from the same app revision before local workflow edits, not a new gate execution. Linux's 90 tests are distinct from the native macOS gate's 95; do not combine their counts or imply a regression from OS-specific test sets.
- Both build and test emitted **two app-code dead-code warnings**, not dependency compatibility warnings: `RemoteCommand` variants never constructed (`src/now_playing.rs:17`), and `Awake` tuple field never read (`src/platform/linux/power.rs:16`). These are a concrete risk for `-D warnings`, not proof of an actual strict Clippy failure; Clippy was not run. Owner: ticket 03/Linux maintainer to diagnose and fix without blanket warning suppression, then verify on the native runner.
- Job steps contain neither formatting nor Clippy. This evidence cannot pass ticket 02 or ticket 03's new strict-lint criterion. It does establish existing native pinned-toolchain build/test coverage that the original gate had not retrieved.

Latest listed run [46952880727](https://github.com/mahi160/tbis/actions/runs/46952880727), SHA `770a67cd6513eb7630343fbfe7973e12a7129f49`, has failed build/skipped tests and no fmt/Clippy step in returned metadata. This differs from the local revision, so no cause, regression or acceptance claim is inferred; its failure was not diagnosed in ticket 07.

## Local native capability probes

```sh
docker info --format '{{.OSType}}/{{.Architecture}}'
docker image inspect ubuntu:24.04 --format '{{.Os}}/{{.Architecture}}'
```

Info succeeded: **linux/aarch64**. Image inspection failed: **No such image: ubuntu:24.04**. An earlier local image listing had included that tag; its later absence is recorded rather than assuming a usable environment. No pull, emulated run, toolchain install or native test attempted. An arm64 Docker VM is not native x86-64 evidence.

## Remaining blockers and owners

| Ticket | Decision | Needed next / owner |
| --- | --- | --- |
| 01 | PASS retained | None; reuse native macOS evidence |
| 02 | HOLD | CI maintainer supplies actual Rust-only PR run/job evidence for proposed fmt workflow; per-run policy now resolved |
| 03 | HOLD | Linux maintainer supplies approved native runner/current strict command evidence, investigates the two observed app warnings; existing baseline build/test reused |
| 04 | PASS retained | None; workflow inspection/native macOS evidence unchanged |
| 05 | PASS retained | None; reuse disposable atomic scenarios |
| 06 | PASS retained | None; previous current-warning evidence retained, no new Cargo emission claimed |
| 07 | HOLD | Product owner supplies approved isolated session/capture scope; native macOS tester records repeated comparable cold/warm timings, idle CPU/memory, Library/fixture conditions and available GPU data |

The original block/zip warning ownership and dependency-version freeze remain unchanged. No fresh Cargo run occurred in this follow-up, so no fresh warning reproduction claimed. No performance measurement or speedup claim.

## Subsequent owner-assisted attempt — 2026-12-16, 15:25–15:29 UTC

**HOLD retained.** Reused all passing checks, the confirmed per-workflow-run formatting policy, and historical native Linux run 46576786233. No unchanged Cargo batch or disposable regression rerun. Starting HEAD and seven-file tracked diff remain identical to the record above (38 insertions, 6 deletions).

### Actual CI evidence recheck

Repeated these read-only commands (exit 0):

```sh
gh run list --repo mahi160/tbis --workflow linux.yml --event pull_request --limit 30 --json databaseId,headSha,status,conclusion,url
gh run list --repo mahi160/tbis --workflow linux.yml --limit 15 --json databaseId,event,headSha,status,conclusion,url
```

PR query again returned `[]`; general query returned the same nine push runs, latest 46952880727. No new actual PR formatting evidence or native strict-Clippy evidence obtained in this bounded query. Proposed fmt/Clippy workflow edits remain local. Owner clarified they use GitHub Actions Free; explained that “CI maintainer” means the repository owner managing Actions, not a separate service/person. No publishing or dispatch authorization was given. No runner access or new logs supplied. Tickets 02/03 remain blocked; the two historical Linux app-warning risks remain unresolved, not reproduced or suppressed.

### Guest-session offer and provenance check

Owner supplied a guest-account server locator privately, authorized doing the measurement here, and replied “done” to a request for an isolated already-authenticated native session with metrics-only scope. Locator omitted from evidence. No password/token requested or saved credentials read. No titles/art captured, authentication attempted, playback started, existing process stopped, or normal account replaced. Owner-reported readiness does not establish profile isolation, Home state or build provenance.

Read-only process discovery found only PID **23868**, `/Applications/tbis.app/Contents/MacOS/tbis`. Repository `target/` and the previously measured `target/release/tbis` are now absent. Actual commands:

```sh
ps -axo pid=,comm= | grep -i '[t]bis'
find . -maxdepth 3 -type f -name tbis -not -path './.git/*'
type -a tbis
stat -f '%z bytes' /Applications/tbis.app/Contents/MacOS/tbis
shasum -a 256 /Applications/tbis.app/Contents/MacOS/tbis
/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' /Applications/tbis.app/Contents/Info.plist
/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' /Applications/tbis.app/Contents/Info.plist
```

Process discovery/stat/hash/plist succeeded; repository search found no executable; `type -a tbis` failed (not on PATH). Installed app reports **0.12.0**, **20,026,768 bytes**, SHA-256 `20c4a094174fd56160b39f808f584002694defd151919d4b2b297a770a612d49`. This is not the recorded gate artifact (36,964,896 bytes, SHA-256 `b47973485792448d9d9a3c05fcf67463061846b9f8b47682fa250940badf9bdc`); its revision/profile are unverified. Host recheck: macOS 27.2.1 / 26B131, arm64. No app installation or rebuild performed.

A limited process-only observation ran `date -u '+%Y-%m-%dT%H:%M:%SZ'; ps -p 23868 -o pid=,%cpu=,rss=,etime=` five times, sleeping 2 seconds between samples (15:28:25–15:28:33 UTC). All succeeded:

| Sample | ps %CPU | RSS (KiB) |
| --- | --- | --- |
| 1 | 0.0 | 66048 |
| 2 | 0.0 | 66112 |
| 3 | 0.0 | 66160 |
| 4 | 6.0 | 68864 |
| 5 | 16.6 | 84080 |

These are **non-acceptance process observations**, not a controlled idle-Home baseline: app state, isolation, workload, viewport/theme/display/power and revision were not verified. `ps %CPU` is its reported utilization, not a measured per-interval CPU delta; RSS is not physical footprint. Do not compare these samples with the gate build or claim performance. Cold/warm actionable Home timing, controlled idle CPU/memory, GPU, Library/fixture counts and conditions still have **n=0 qualifying samples**. No server/version inferred from the supplied locator.

### Final decisions and authorization boundary

- **01/04/05/06: PASS retained**, no affected changes.
- **02: HOLD**, actual Rust-only PR/job evidence needed from repository owner; per-run policy stays resolved.
- **03: HOLD**, approved pre-provisioned native Ubuntu 24.04 x86-64 / Rust 1.99.1 runner or owner logs needed, including Clippy availability, strict command and warning-failure evidence; reuse historical locked build/test unless a source fix requires reruns. Linux maintainer/repository owner owns the warning diagnosis and native verification.
- **07: HOLD**, owner/native macOS tester must identify an isolated authenticated session using a provenance-matched gate executable, then collect repeated comparable measurements. Guest-account availability alone does not complete the baseline.

`git diff --check` and `git diff --exit-code -- Cargo.toml Cargo.lock` passed before the evidence-only edits. No source, workflow or dependency edits in this attempt. No provisioning, install, dispatch, commit, push, tag or release; no new Cargo warning-emission claim. Phase 2 remains blocked. Stop here.

