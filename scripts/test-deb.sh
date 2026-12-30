#!/bin/sh
# Installs the package `$1` in clean containers of the systems it is offered for and
# checks that every library the binary links is there. Needs Docker; CI runs it.
set -eu
deb=$(realpath "$1")

for image in ubuntu:24.04 ubuntu:26.04 debian:13; do
    echo "== $image"
    docker run --rm --platform linux/amd64 -v "$deb:/tmp/tbis.deb:ro" "$image" sh -c '
        set -eu
        export DEBIAN_FRONTEND=noninteractive
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends /tmp/tbis.deb >/dev/null
        binary=$(dpkg -L "$(dpkg-deb -f /tmp/tbis.deb Package)" | grep "^/usr/bin/")
        ! ldd "$binary" | grep "not found"
    '
done
