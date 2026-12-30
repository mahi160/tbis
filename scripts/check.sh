#!/bin/sh
# Everything CI checks that this machine can, before pushing. Code for another OS
# only builds there: dispatch its workflow (`gh workflow run linux.yml --ref <branch>`).
set -eu
cd "$(dirname "$0")/.."

cargo fmt --all -- --check
sh scripts/test-versioning.sh
sh scripts/test-publish.sh
cargo clippy --release --all-targets --locked -- -D warnings
cargo test --release --locked
