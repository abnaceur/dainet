DAInet Public40 desktop preview for Windows and macOS

Install QEMU with qemu-system-x86_64 and qemu-img using the instructions
for your platform at https://www.qemu.org/download/. Allow 4 GiB of available
RAM, 12 GiB of free disk space for setup, and Internet access. The virtual
disk grows as needed up to 24 GiB. Additional models need additional space.

Windows x64: Run the setup .exe, then open DAInet from Start.
macOS (Intel or Apple silicon): Extract the entire zip with Archive Utility.
Move DAInet.app to your Applications folder and open it. The included
Install DAInet.command can also copy the app to ~/Applications and open it.
The launcher uses Terminal to show progress and errors. Host launchers are
unsigned previews. Use a host whose software policy permits local previews.

The first launch verifies a Debian base image, then installs the DAInet
desktop and Debian packages. Keep the launcher and VM windows open. When
prompted inside the VM window, choose a password for dainet-owner, then sign
in as that user. Open DAInet from the guest applications menu. The guest
desktop has a Join-DAInet.html link to the current join guide. Joining and
sharing are separate choices. Apple silicon uses x86-64 software emulation,
so the first installation and inference can be slow.

Shut down using the guest desktop menu before exiting QEMU. Reopening DAInet
uses the same virtual disk. Removing the launcher preserves the disk. On
Windows uninstall through Installed apps. On macOS remove the app bundle.
Back up the disk while the VM is powered off. It contains the node identity,
model data and journals. The paths are:
  Windows: %LOCALAPPDATA%\DAInet\Guest\desktop.qcow2
  macOS:   ~/Library/Application Support/DAInet/Guest/desktop.qcow2
