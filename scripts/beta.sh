#!/bin/sh
# Builds the macOS beta on this Mac: "tbis beta" installs beside the released tbis, keeps
# its own sign-in and settings, and does not update itself. Published betas, for every
# platform, come from merging to main (.github/workflows/beta.yml).
set -eu
cd "$(dirname "$0")/.."

TBIS_CHANNEL=beta sh scripts/bundle.sh
echo "to install: cp -R target/tbis-beta.app /Applications/"
