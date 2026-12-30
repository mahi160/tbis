#!/bin/sh
# What tbis builds with, against the newest release of each. Where each is pinned and
# why some are held back: docs/dependencies.md. Needs curl, jq and a signed-in gh.
set -eu
cd "$(dirname "$0")/.."

row() { printf '%-26s %-28s %s\n' "$1" "$2" "$3"; }
# the versions Cargo.lock has of the crate `$1`
locked() {
    awk -v name="\"$1\"" '$1 == "name" && $3 == name { getline; gsub(/"/, "", $3); printf "%s ", $3 }' Cargo.lock
}
crate() {
    row "$1" "$(locked "$1")" \
        "$(curl -fsS -A tbis-versions "https://crates.io/api/v1/crates/$1" | jq -r .crate.max_stable_version)"
}
release() { gh release view -R "$1" --json tagName -q .tagName; }

row "" PINNED LATEST
echo "-- UI"
crate gpui-kit
crate gpui
crate gpui_renderer_d3d11
echo "-- video"
row "mpv (source)" "-" "$(release mpv-player/mpv)"
command -v brew >/dev/null && row "mpv (macOS, Homebrew)" \
    "$(brew list --versions mpv | cut -d' ' -f2)" "$(brew info --json=v2 mpv | jq -r '.formulae[0].versions.stable')"
row "libmpv (Windows build)" "$(jq -r .libmpv.release scripts/windows-deps.json)" "$(release shinchiro/mpv-winbuild-cmake)"
row "  its mpv" "$(jq -r .libmpv.mpv scripts/windows-deps.json)" ""
crate libmpv-sys
row "Vulkan-Loader (Windows)" "$(jq -r .vulkanLoader.tag scripts/windows-deps.json | sed 's/vulkan-sdk-//')" \
    "$(gh api 'repos/KhronosGroup/Vulkan-Loader/git/matching-refs/tags/vulkan-sdk-' -q '.[].ref' | sed 's/.*vulkan-sdk-//' | sort -V | tail -n 1)"
echo "-- toolchain"
row Rust "$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)" "$(release rust-lang/rust)"
echo "-- other crates"
for name in reqwest rustls rustls-platform-verifier tokio tokio-tungstenite windows zbus wayland-client objc2 dirs zip; do
    crate "$name"
done
echo "-- GitHub Actions"
grep -rhoE 'uses: [^ ./][^ ]+@[^ ]+' .github | sed 's/uses: //' | sort -u | while IFS=@ read -r action pinned; do
    [ "$action" = dtolnay/rust-toolchain ] && continue # a branch, not a release
    row "$action" "$pinned" "$(release "$action")"
done
