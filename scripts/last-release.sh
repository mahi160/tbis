#!/bin/sh
# Prints the newest release tag in HEAD's history: `vMAJOR.MINOR.PATCH` and nothing
# else, so a stray `v2` or a release candidate is never a baseline. Prints nothing
# before the first release. next-version.sh and release-notes.sh both start here.
set -eu
cd "$(dirname "$0")/.."

tags=$(git tag --list 'v*' --merged HEAD --sort=-v:refname)
printf '%s\n' "$tags" |
    grep -E '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' |
    head -n 1
