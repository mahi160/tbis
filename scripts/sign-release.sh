#!/bin/sh
# Writes <zip>.sig beside each zip for the in-app updater (src/update.rs): an Ed25519
# signature of the line `shasum -a 256` prints for it, so a signature holds for that
# name, and so that version and platform, only.
#
# Needs TBIS_UPDATE_SIGNING_KEY (the private key, PEM) and an OpenSSL with Ed25519,
# named by $OPENSSL if `openssl` is not one.
set -eu
: "${TBIS_UPDATE_SIGNING_KEY:?is not set}"
openssl=${OPENSSL:-openssl}
public=$(tr -d '[:space:]' < "$(dirname "$0")/../assets/update-public-key.hex")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(umask 077 && printf '%s\n' "$TBIS_UPDATE_SIGNING_KEY" > "$work/key.pem")

# every app would refuse an update signed with any other key
derived=$("$openssl" pkey -in "$work/key.pem" -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n')
if [ "$derived" != "$public" ]; then
    echo "the signing key does not match assets/update-public-key.hex" >&2
    exit 1
fi

for zip; do
    (cd "$(dirname "$zip")" && shasum -a 256 "$(basename "$zip")") > "$work/line"
    "$openssl" pkeyutl -sign -inkey "$work/key.pem" -rawin -in "$work/line" -out "$zip.sig"
done
