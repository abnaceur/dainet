#!/bin/sh
set -eu
if [ "$#" -ne 2 ]; then echo 'Usage: sign-release.sh PACKAGE.deb SIGNING_KEY_ID' >&2; exit 2; fi
# Key material is provided by the operator; never included in a package.
gpg --batch --yes --local-user "$2" --armor --detach-sign "$1.sha256"
