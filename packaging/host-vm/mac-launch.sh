#!/bin/sh
set -eu
dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
case "$(/usr/bin/uname -m)" in
    arm64) arch=arm64 ;;
    x86_64) arch=amd64 ;;
    *) echo 'Unsupported Mac CPU' >&2; exit 1 ;;
esac
exec /usr/bin/open -a Terminal "$dir/dainet-vm-$arch"
