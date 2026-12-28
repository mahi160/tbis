#!/bin/sh
# Publishes HEAD as v<version>: tag, push, release, assets. Safe to run again after a
# failure part way (Actions: "Re-run failed jobs"): what is already there is checked
# and kept, and anything that differs stops it. Never force-pushes or replaces a
# complete asset.
#
# usage: publish-release.sh <version> <notes.md> <asset>...
set -eu
version=$1
notes=$2
shift 2
tag="v$version"
head=$(git rev-parse HEAD)

# assigned first, so a remote that can't be read is not taken for one without the tag
remote=$(git ls-remote origin "refs/tags/$tag")
remote=$(printf '%s' "$remote" | cut -f1)
if [ -z "$remote" ]; then
    git tag -f "$tag" >/dev/null
    git push --atomic origin HEAD:prod "refs/tags/$tag"
elif [ "$remote" != "$head" ]; then
    echo "$tag is already on $remote, not on this release ($head)" >&2
    exit 1
fi

# a draft until every asset is up, so no one is offered half a release
if ! gh release view "$tag" >/dev/null 2>&1; then
    gh release create "$tag" --draft --verify-tag --title "tbis $version" --notes-file "$notes"
fi
published=$(gh release view "$tag" --json assets --jq '.assets[] | "\(.name) \(.digest)"')
for asset; do
    name=$(basename "$asset")
    there=$(printf '%s\n' "$published" | awk -v name="$name" '$1 == name { print $2 }')
    ours="sha256:$(sha256sum "$asset" | cut -d' ' -f1)"
    case $there in
        "$ours") ;;
        # never uploaded, or cut off before GitHub recorded a digest
        "" | null) gh release upload "$tag" "$asset" --clobber ;;
        *)
            echo "$name is already published with other contents ($there, not $ours)" >&2
            exit 1
            ;;
    esac
done
gh release edit "$tag" --draft=false
