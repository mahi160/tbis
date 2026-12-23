# 05: Publish the release branch and tag together

**What to build:** A concurrent production push cannot leave a newly published version tag without the matching branch update.

**Phase:** 1 — Development environment and baseline  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** None (can start immediately)

## Scope

Limit the change to publication of the two refs. Do not push, tag or create a release.

## Acceptance criteria

- [x] A rejected branch update also rejects the tag.
- [x] Release creation follows successful publication of both refs.

## Handoff

Changed only the release ref publication command in `.github/workflows/release.yml` to `git push --atomic origin HEAD:prod "v$VERSION"`. The branch and version tag are requested as one remote transaction, so a rejected branch update cannot publish the tag alone. Release creation remains immediately after the push in the existing fail-fast run step. No force push, fallback, dependency or unrelated workflow change was added; tickets 01–04 changes are preserved.

Inspected the workflow and confirmed `--atomic` is available via `git push -h` (help only; no push attempted). No builds, tests, formatting, Clippy, commits, pushes, tags, workflow dispatches or releases were performed. Remote transaction behavior remains unverified; acceptance boxes are reserved for the gate.

[07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md) must use disposable local repositories to confirm that a concurrent non-fast-forward branch update rejects the whole atomic push, leaves the remote branch unchanged and creates no version tag. Confirm the successful case publishes both refs at the intended revision, and inspect the run step's failure handling to ensure release creation follows only a successful push. Do not publish real refs or releases. Record actual evidence, including any missing coverage. Remote atomic-push support is not verified here; lack of support must fail closed, with no non-atomic retry.

## Gate 07 decision — 2026-12-15

PASS — disposable local repositories verified success publishes both intended refs, concurrent branch rejection publishes neither update nor tag, and unsupported atomic publication fails closed. Local release marker reached only on success; inspected actual workflow fail-fast ordering. Both criteria satisfied; no real ref or release publication. See [gate evidence and retained regression script](../evidence/07-verification.md).

Implementation handoff above is historical; this decision supersedes its pending-verification statements.
