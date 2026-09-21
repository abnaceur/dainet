#!/bin/sh
set -eu
if [ "$#" -ne 3 ]; then
    echo 'Usage: verify-release.sh PACKAGE SIGNATURE.asc TRUSTED_FULL_FINGERPRINT' >&2
    exit 2
fi
package=$1
signature=$2
fingerprint=$3
checksum=$package.sha256
case "$fingerprint" in
    *[!0-9A-Fa-f]*|'') echo 'Trusted identity must be a full hexadecimal fingerprint.' >&2; exit 2 ;;
esac
if [ "${#fingerprint}" -ne 40 ]; then
    echo 'Trusted identity must be a full 40-character fingerprint.' >&2
    exit 2
fi
for path in "$package" "$checksum" "$signature"; do
    if [ ! -f "$path" ] || [ -L "$path" ]; then
        echo "Release input is not a regular non-symlink file: $path" >&2
        exit 1
    fi
done
actual=$(sha256sum "$package" | awk '{print $1}')
recorded=$(awk 'NR==1 {print $1} NR>1 {extra=1} END {if (extra) exit 1}' "$checksum") || {
    echo 'Checksum file must contain exactly one record.' >&2
    exit 1
}
if [ "$actual" != "$recorded" ]; then
    echo 'Checksum does not match the release artifact.' >&2
    exit 1
fi
expected=$(printf '%s' "$fingerprint" | tr '[:lower:]' '[:upper:]')
valid=$(gpg --batch --status-fd 1 --verify "$signature" "$checksum" 2>/dev/null |
    awk -v expected="$expected" '$1=="[GNUPG:]" && $2=="VALIDSIG" && ($3==expected || $NF==expected) {print expected; exit}')
if [ "$valid" != "$expected" ]; then
    echo 'Signature is not from the trusted full fingerprint.' >&2
    exit 1
fi
echo "RELEASE_ARTIFACT_CHECKSUM_AND_SIGNATURE_PASS $actual $expected"
