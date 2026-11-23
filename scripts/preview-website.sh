#!/bin/sh
# Serve the portfolio and its release downloads for local review.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd -P)
dist="$root/dist"
linux=dainet-linux-amd64-0.2.0-public40-candidate
hosts="$dist/host-vm-public40"
port=${1:-18943}

(cd "$dist" && sha256sum -c "$linux.tar.gz.sha256")
(cd "$hosts" && sha256sum -c SHA256SUMS)

webroot=$(mktemp -d)
trap 'rm -rf "$webroot"' EXIT
mkdir -p "$webroot/downloads/public40"
ln -s "$root/website/index.html" "$root/website/assets" "$webroot/"
ln -s "$dist/$linux.tar.gz" "$dist/$linux.tar.gz.sha256" \
    "$dist/$linux.tar.gz.sha256.asc" "$webroot/"
ln -s "$dist/$linux/INSTALL.txt" "$webroot/install.txt"
ln -s "$dist/$linux/development-release.gpg" "$webroot/preview-public.gpg"
ln -s "$hosts/dainet-public40-windows-x64-setup.exe" \
    "$hosts/dainet-public40-macos.zip" "$hosts/SHA256SUMS" "$webroot/downloads/public40/"

python3 -m http.server "$port" --bind 127.0.0.1 --directory "$webroot"
