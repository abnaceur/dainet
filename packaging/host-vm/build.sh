#!/bin/sh
# Build both host packages from the immutable Public40 Linux archive.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
root=$(dirname "$(dirname "$here")")
archive=${1:-"$root/dist/dainet-linux-amd64-0.2.0-public40-candidate.tar.gz"}
output=${2:-"$root/dist/host-vm-public40"}
mkdir -p "$output"
output=$(cd "$output" && pwd -P)
work=$(mktemp -d "$output/.build.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
python3 "$here/prepare-seed.py" "$archive" "$work/seed"
genisoimage -quiet -output "$work/seed.iso" -volid cidata -rock -joliet "$work/seed"
for target in windows-amd64 darwin-amd64 darwin-arm64; do
    GOOS=${target%-*} GOARCH=${target#*-} CGO_ENABLED=0 go build -trimpath \
        -buildvcs=false -ldflags='-s -w' -o "$work/$target" "$here/launcher.go"
done
win=dainet-public40-windows-x64-setup.exe
mac=dainet-public40-macos.zip
makensis -V2 "-DOUTPUT=$work/$win" "-DLAUNCHER=$work/windows-amd64" \
    "-DSEED=$work/seed.iso" "$here/windows.nsi"
python3 "$here/make-mac-archive.py" "$work" "$work/seed.iso" "$work/$mac"
(cd "$work" && sha256sum "$win" "$mac" > SHA256SUMS)
mv "$work/$win" "$work/$mac" "$work/SHA256SUMS" "$output/"
