#!/bin/sh
# Builds target/tbis-<version>-linux-amd64.deb (ADR-0002: the distro supplies libmpv).
# Run on the oldest system it should install on (CI: Ubuntu 24.04), after
# scripts/setup-linux-deps.sh. TBIS_CHANNEL=beta builds target/tbis-beta-linux-amd64.deb,
# a separate package that installs beside the released one.
set -eu
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
name=tbis
title=tbis
id=io.github.mahi160.tbis
file="tbis-$version-linux-amd64.deb"
if [ "${TBIS_CHANNEL:-}" = beta ]; then
    name=tbis-beta
    title="tbis beta"
    id=$id.beta
    file=tbis-beta-linux-amd64.deb
    # apt only replaces an installed beta with a higher version
    version="$version+$(git log -1 --format=%ct)"
fi

cargo build --profile dist --locked

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/root"
install -Dm755 target/dist/tbis "$root/usr/bin/$name"
install -Dm644 assets/icon.svg "$root/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 LICENSE "$root/usr/share/doc/$name/copyright"
mkdir -p "$root/usr/share/applications" "$root/usr/share/metainfo" "$root/DEBIAN" "$work/debian"
source=packaging/linux/io.github.mahi160.tbis
sed -e "s/io\.github\.mahi160\.tbis/$id/g" -e "s/^Name=tbis$/Name=$title/" -e "s/^Exec=tbis$/Exec=$name/" \
    "$source.desktop" > "$root/usr/share/applications/$id.desktop"
sed -e "s/io\.github\.mahi160\.tbis/$id/g" -e "s|<name>tbis</name>|<name>$title</name>|" \
    "$source.metainfo.xml" > "$root/usr/share/metainfo/$id.metainfo.xml"

# the packages of the linked libraries; the Vulkan, EGL and Wayland ones are loaded at
# run time and the certificates are read at run time, so they are named by hand
echo "Source: tbis" > "$work/debian/control"
binary="$root/usr/bin/$name"
linked=$(cd "$work" && dpkg-shlibdeps -O "$binary" | sed 's/^shlibs:Depends=//')

cat > "$root/DEBIAN/control" <<EOF
Package: $name
Version: $version
Architecture: amd64
Maintainer: mahi160 <https://github.com/mahi160/tbis>
Section: video
Priority: optional
Depends: $linked, ca-certificates, libvulkan1, libegl1, libwayland-client0, libwayland-cursor0, libwayland-egl1
Recommends: mesa-vulkan-drivers
Homepage: https://github.com/mahi160/tbis
Description: Watch your Jellyfin library
 Browse your Jellyfin library and play movies and series with embedded mpv.
 Needs a Wayland session.
EOF

chmod -R u=rwX,go=rX "$root"
dpkg-deb --root-owner-group --build "$root" "target/$file"
