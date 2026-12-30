#!/bin/sh
# Writes the GPL Corresponding Source (ADR-0004) for a built app (`$2`, default
# target/tbis.app) to the tar file `$1`: tbis at HEAD, plus the source archive and Homebrew formula
# (its build recipe and patches) of each component listed in the bundle.
# Run in the same environment as scripts/bundle.sh, so the Homebrew formula
# versions match what was bundled.
set -eu
cd "$(dirname "$0")/.."

out=$(realpath "$(dirname "$1")")/$(basename "$1")
list=${2:-target/tbis.app}/Contents/Resources/bundled-components.txt
cellar=$(brew --cellar)
work=$(mktemp -d)
dir="$work/sources"
mkdir -p "$dir/formulae"

git archive --format=tar.gz --prefix=tbis/ -o "$dir/tbis.tar.gz" HEAD

while read -r component; do
    formula=${component%-*} # "<formula>-<version>"; versions contain no '-'
    current=$(brew info --formula --json=v1 "$formula" |
        jq -r '.[0] | .versions.stable + (if .revision > 0 then "_\(.revision)" else "" end)')
    if [ "$formula-$current" != "$component" ]; then
        echo "bundled $component but the formula is now $current; rebuild the bundle first" >&2
        exit 1
    fi
    # --formula: some names (mpv) are also casks
    brew fetch --formula --quiet --build-from-source "$formula"
    src=$(brew --cache --formula --build-from-source "$formula")
    if [ -d "$src" ]; then # git checkout (e.g. x264)
        tar -czf "$dir/$(basename "$src").tar.gz" -C "$(dirname "$src")" "$(basename "$src")"
    else
        cp "$src" "$dir/"
    fi
    # The installed keg has the recipe even when Homebrew uses API-only metadata.
    cp "$cellar/$formula/${component##*-}/.brew/$formula.rb" "$dir/formulae/"
done < "$list"

tar -cf "$out" -C "$work" sources
rm -rf "$work"
