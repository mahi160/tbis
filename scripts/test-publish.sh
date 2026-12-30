#!/bin/sh
# publish-release.sh against a local bare remote and a fake `gh`: no release is made.
set -eu
scripts=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir "$work/bin" "$work/state"
cat > "$work/bin/gh" <<'EOF'
#!/bin/sh
# release view|create|upload|edit, kept in $STATE. $FAIL names a step that fails: an
# upload leaves its asset behind without a digest, as a cut connection does.
set -eu
verb=$2
shift 3
release="$STATE/release"
case $verb in
    view)
        [ -d "$release" ] || exit 1
        for asset in "$release"/assets/*; do
            [ -f "$asset" ] || continue
            name=$(basename "$asset")
            if [ -f "$release/partial/$name" ]; then
                echo "$name null"
            else
                echo "$name sha256:$(sha256sum "$asset" | cut -d' ' -f1)"
            fi
        done
        ;;
    create)
        [ "${FAIL:-}" != create ] || exit 1
        mkdir -p "$release/assets" "$release/partial"
        touch "$release/draft"
        ;;
    upload)
        name=$(basename "$1")
        cp "$1" "$release/assets/$name"
        echo "$name" >> "$STATE/uploads"
        if [ "${FAIL:-}" = "$name" ]; then
            touch "$release/partial/$name"
            exit 1
        fi
        rm -f "$release/partial/$name"
        ;;
    edit) rm -f "$release/draft" ;;
esac
EOF
chmod +x "$work/bin/gh"
export STATE="$work/state" PATH="$work/bin:$PATH"
export GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@t
export GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@t

git init -q --bare "$work/remote.git"
git init -q "$work/repo"
cd "$work/repo"
git remote add origin "$work/remote.git"
git commit -q --allow-empty -m "chore(release): v1.0.0"
echo notes > notes.md
echo one > a.zip
echo two > b.zip

publish() { sh "$scripts/publish-release.sh" 1.0.0 notes.md a.zip b.zip >/dev/null 2>&1; }
fail() { echo "FAIL: $1" >&2; exit 1; }
tagged() { git -C "$work/remote.git" rev-parse refs/tags/v1.0.0; }
uploads() { tr '\n' ' ' < "$STATE/uploads"; }

# fails just after the push
# in subshells: some `sh`s (macOS) keep a variable set on a function call
! (FAIL=create publish) || fail "a failed create passed"
[ "$(tagged)" = "$(git rev-parse HEAD)" ] || fail "tag not pushed"

# fails midway through the upload; the rerun has no local tag, as a fresh checkout
git tag -d v1.0.0 >/dev/null
! (FAIL=b.zip publish) || fail "a failed upload passed"
[ -f "$STATE/release/draft" ] || fail "half a release was published"
publish || fail "rerun"
[ ! -f "$STATE/release/draft" ] || fail "still a draft"
[ "$(uploads)" = "a.zip b.zip b.zip " ] || fail "uploaded again: $(uploads)"
publish || fail "a finished release is not an error"
[ "$(uploads)" = "a.zip b.zip b.zip " ] || fail "uploaded again: $(uploads)"

# other bytes under a published name
echo changed > a.zip
! publish || fail "changed bytes accepted"
[ "$(cat "$STATE/release/assets/a.zip")" = one ] || fail "asset replaced"

# the tag on another revision
git commit -q --allow-empty -m other
before=$(tagged)
! publish || fail "conflicting tag accepted"
[ "$(tagged)" = "$before" ] || fail "tag moved"
echo ok
