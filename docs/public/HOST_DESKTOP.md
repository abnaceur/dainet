# DAInet Public40 for Windows and macOS

These preview packages run the signed Public40 desktop in a Debian 12 virtual
machine. Install QEMU with its x86-64 system emulator and image utility before
opening DAInet. On Apple silicon the guest runs under software emulation.
First launch needs an Internet connection to download the verified Debian image
and desktop packages. Allow 4 GiB of available RAM and at least 12 GiB of free
disk space. The guest has two virtual CPUs, 3 GiB of RAM and a virtual disk that
can grow to 24 GiB. [QEMU platform downloads](https://www.qemu.org/download/)

| Host | Package in `dist/host-vm-public40/` | Opening DAInet |
| --- | --- | --- |
| Windows x64 | `dainet-public40-windows-x64-setup.exe` | Run the installer as your normal user, then choose DAInet in Start. |
| macOS, Intel or Apple silicon | `dainet-public40-macos.zip` | Extract with Archive Utility, copy DAInet.app into Applications and open it. The included install command can copy it to your per-user Applications folder. |

The console shows download progress messages and startup errors. In the VM,
set a password for `dainet-owner` and sign in at the graphical prompt. Open DAInet
from the applications menu. To join the open testnet, open the Join-DAInet.html
bookmark on the guest desktop and follow the current profile and fingerprint
instructions inside the guest. Shut down using the guest's desktop menu.

Uninstall through Windows Installed apps or move the Mac application to the
Trash. The guest disk remains in `%LOCALAPPDATA%\DAInet\Guest\desktop.qcow2` or
`~/Library/Application Support/DAInet/Guest/desktop.qcow2`. Reinstalling uses
that same disk. Back it up with the guest shut down. Deleting the disk permanently
removes its node identity, configuration, model data and journals.

## Build the preview packages

Use Linux with Go, Python 3.11+, NSIS 3, genisoimage, gpgv and sha256sum.
Place the original Public40 Linux candidate archive in `dist/`, then run:

```sh
packaging/host-vm/build.sh
(cd dist/host-vm-public40 && sha256sum -c SHA256SUMS)
```

The script also accepts the archive path and output directory as positional
arguments. The guest installer verifies the embedded Debian package against the
Public40 preview release key. Windows Authenticode signing, Apple Developer ID
signing, notarization and target-host acceptance remain pending. Hosts that
require approved publisher signatures can block these packages.

## Review the website locally

From the repository root, run `sh scripts/preview-website.sh` and open
`http://127.0.0.1:18943/#downloads`. The script serves the website with the
prepared Public40 Linux bundle and both host installers. It maps the two host
packages and their `SHA256SUMS` from `dist/host-vm-public40/` to
`/downloads/public40/`. The operator hosts the current network profile separately.
