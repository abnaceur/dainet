#!/bin/sh
set -eu
if [ "$#" -ne 2 ]; then
    echo 'Usage: sign-release.sh PACKAGE FULL_SIGNING_FINGERPRINT' >&2
    exit 2
fi
package=$1
fingerprint=$2
checksum=$package.sha256
signature=$checksum.asc
case "$fingerprint" in
    *[!0-9A-Fa-f]*|'') echo 'Signing identity must be a full hexadecimal fingerprint.' >&2; exit 2 ;;
esac
if [ "${#fingerprint}" -ne 40 ]; then
    echo 'Signing identity must be a full 40-character fingerprint.' >&2
    exit 2
fi
if [ ! -f "$package" ] || [ -L "$package" ] || [ ! -f "$checksum" ] || [ -L "$checksum" ]; then
    echo 'Package and checksum must be regular non-symlink files.' >&2
    exit 1
fi
if [ -e "$signature" ]; then
    echo "Refusing to overwrite existing signature: $signature" >&2
    exit 1
fi
actual=$(sha256sum "$package" | awk '{print $1}')
recorded=$(awk 'NR==1 {print $1} NR>1 {extra=1} END {if (extra) exit 1}' "$checksum") || {
    echo 'Checksum file must contain exactly one record.' >&2
    exit 1
}
if [ "$actual" != "$recorded" ]; then
    echo 'Checksum does not match the release artifact.' >&2
    exit 1
fi
resolved=$(gpg --batch --with-colons --fingerprint "$fingerprint" 2>/dev/null | awk -F: '$1=="fpr" {print $10; exit}')
if [ "$(printf '%s' "$resolved" | tr '[:lower:]' '[:upper:]')" != "$(printf '%s' "$fingerprint" | tr '[:lower:]' '[:upper:]')" ]; then
    echo 'Requested signing fingerprint is unavailable or ambiguous.' >&2
    exit 1
fi
# Key material and custody evidence are supplied by the release authority and
# never included in the repository or package.
gpg --batch --local-user "$fingerprint" --armor --detach-sign --output "$signature" "$checksum"
expected=$(printf '%s' "$fingerprint" | tr '[:lower:]' '[:upper:]')
valid=$(gpg --batch --status-fd 1 --verify "$signature" "$checksum" 2>/dev/null |
    awk -v expected="$expected" '$1=="[GNUPG:]" && $2=="VALIDSIG" && ($3==expected || $NF==expected) {print expected; exit}')
if [ "$valid" != "$expected" ]; then
    echo 'Generated signature is not bound to the requested primary/signing fingerprint.' >&2
    exit 1
fi
echo "Release checksum signed and locally verified: $signature"
