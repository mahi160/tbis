#!/bin/sh
# Builds the beta on this Mac, without CI: "tbis beta" installs beside the released
# tbis, keeps its own sign-in and settings, and does not update itself. `--publish`
# also puts it up as a GitHub prerelease, which the released app never offers as an
# update, with the sources its GPL parts require (ADR-0004).
#
# usage: beta.sh [--publish]
set -eu
cd "$(dirname "$0")/.."

case ${1:-} in
    "" | --publish) ;;
    *)
        echo "usage: beta.sh [--publish]" >&2
        exit 2
        ;;
esac
if [ "${1:-}" = --publish ]; then
    # before the long build; the release and its sources are made from HEAD
    if [ -n "$(git status --porcelain)" ]; then
        echo "commit first: the beta is published from HEAD" >&2
        exit 1
    fi
    git fetch -q origin
    if [ -z "$(git branch -r --contains HEAD)" ]; then
        echo "push first: HEAD is not on origin" >&2
        exit 1
    fi
fi

TBIS_CHANNEL=beta sh scripts/bundle.sh
if [ "${1:-}" != --publish ]; then
    echo "to install: cp -R target/tbis-beta.app /Applications/"
    exit 0
fi

commit=$(git rev-parse --short HEAD)
# not `v...`, so neither the app nor the versioning scripts take it for a release
tag="beta-$(date +%Y%m%d)-$commit"
zip="target/tbis-$tag-macos-arm64.zip"
sources="target/tbis-$tag-sources.tar"
rm -f "$zip" "$sources"
ditto -c -k --keepParent target/tbis-beta.app "$zip"
sh scripts/gpl-sources.sh "$sources" target/tbis-beta.app
gh release create "$tag" --prerelease --target "$(git rev-parse HEAD)" \
    --title "tbis beta $commit" \
    --notes "Test build of $commit for Apple Silicon, macOS 15 or later. It installs beside tbis as **tbis beta**, with its own sign-in and settings, and does not update itself.

It isn't signed with an Apple Developer ID, so after moving it to Applications run:

\`\`\`sh
xattr -dr com.apple.quarantine /Applications/tbis-beta.app
\`\`\`" \
    "$zip" "$sources"
