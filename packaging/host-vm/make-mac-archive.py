"""Assemble a Mac app with separate native, Go-linked launchers (including arm64 ad-hoc signing)."""
import plistlib
import sys
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

bin_dir, seed, output = map(Path, sys.argv[1:])
here = Path(__file__).resolve().parent
prefix = 'DAInet for macOS/'
contents = prefix+'DAInet.app/Contents/'
info = {'CFBundleIdentifier':'org.dainet.desktop.vm', 'CFBundleExecutable':'DAInet',
        'CFBundleName':'DAInet', 'CFBundleDisplayName':'DAInet', 'CFBundlePackageType':'APPL',
        'CFBundleVersion':'40', 'CFBundleShortVersionString':'0.2.0', 'LSMinimumSystemVersion':'12.0'}
with ZipFile(output, 'w', compression=ZIP_DEFLATED, compresslevel=3) as archive:
    def add(name, data, mode=0o644):
        entry = ZipInfo(name)
        entry.create_system = 3
        entry.external_attr = (0o100000 | mode) << 16
        entry.compress_type = ZIP_DEFLATED
        archive.writestr(entry, data)
    add(prefix+'README.txt', (here/'README.txt').read_bytes())
    add(contents+'Info.plist', plistlib.dumps(info))
    add(contents+'MacOS/DAInet', (here/'mac-launch.sh').read_bytes(), 0o755)
    add(contents+'Resources/seed.iso', seed.read_bytes())
    for arch in ('amd64','arm64'):
        add(contents+'MacOS/dainet-vm-'+arch, (bin_dir/('darwin-'+arch)).read_bytes(), 0o755)
    add(prefix+'Install DAInet.command', (here/'mac-install.command').read_bytes(), 0o755)
