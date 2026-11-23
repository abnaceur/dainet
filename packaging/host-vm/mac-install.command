#!/bin/sh
set -eu
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)/DAInet.app
destination="$HOME/Applications/DAInet.app"
mkdir -p "$HOME/Applications"
if [ -e "$destination" ]; then
    if ! diff -qr "$src" "$destination" >/dev/null; then
        echo "An existing DAInet.app is in your Applications folder. Move it aside before installing this version."
        exit 1
    fi
else
    stage=$(mktemp -d "$HOME/Applications/.dainet-install.XXXXXXXX")
    trap 'rmdir "$stage" 2>/dev/null || true' EXIT
    /usr/bin/ditto "$src" "$stage/DAInet.app"
    /bin/mv -n "$stage/DAInet.app" "$HOME/Applications/"
    if [ -e "$stage/DAInet.app" ]; then
        echo "Another installation created DAInet.app. Staged copy is in $stage."
        exit 1
    fi
fi
/usr/bin/open "$destination"
