#!/bin/sh
# Checks next-version.sh and release-notes.sh against throwaway histories. Nothing in
# this checkout is committed or tagged.
set -eu
scripts=$(cd "$(dirname "$0")" && pwd)
repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT
mkdir "$repo/scripts"
cp "$scripts/last-release.sh" "$scripts/next-version.sh" "$scripts/release-notes.sh" "$repo/scripts/"
printf 'version = "0.3.0"\n' >"$repo/Cargo.toml"
cd "$repo"
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.org
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.org
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
git init -q

commit() {
    git commit -q --allow-empty -m "$1"
}

expect() {
    got=$(sh scripts/next-version.sh)
    [ "$got" = "$1" ] || {
        echo "after '$(git log -1 --format=%s)': expected $1, got $got" >&2
        exit 1
    }
}

commit 'chore: start'
expect 0.3.0
git tag v1.2.3
commit 'fix: patch'
expect 1.2.4
commit 'feat(player): minor'
expect 1.3.0

# none of these is a release, so the baseline stays v1.2.3
for tag in v2 v1.2.3-rc.1 v1.02.0 vNext nightly; do
    git tag "$tag"
    commit "fix: after $tag"
    expect 1.3.0
done
notes=$(sh scripts/release-notes.sh)
for subject in 'patch' 'minor' 'after v2'; do
    case $notes in
    *"$subject"*) ;;
    *)
        echo "release notes lack '$subject'" >&2
        exit 1
        ;;
    esac
done

commit 'feat(api)!: breaking subject'
expect 2.0.0
git tag v1.9.9
commit 'fix: patch'
commit 'refactor: swap

BREAKING CHANGE: in the body'
expect 2.0.0
git tag v2.0.0
expect 2.0.1
echo "versioning: ok"
