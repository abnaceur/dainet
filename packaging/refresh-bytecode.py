#!/usr/bin/python3 -I
"""Refresh only packaged Python caches after deterministic-timestamp upgrades."""
import os
from pathlib import Path
import py_compile
import stat


def protected(path, directory=False):
    info = path.lstat()
    kind = stat.S_ISDIR if directory else stat.S_ISREG
    if not kind(info.st_mode) or info.st_uid != os.geteuid() or info.st_mode & 0o022:
        raise ValueError('Unsafe packaged Python path: ' + str(path))


def refresh(folder):
    protected(folder, directory=True)
    cache = folder / '__pycache__'
    if cache.exists() or cache.is_symlink():
        protected(cache, directory=True)
        entries = list(cache.iterdir())
        # Validate the entire cache before removing anything. Unknown entries
        # are preserved and fail configuration rather than broad deletion.
        for entry in entries:
            protected(entry)
            if entry.suffix != '.pyc':
                raise ValueError('Unexpected packaged cache entry: ' + str(entry))
        for entry in entries:
            entry.unlink()
    for source in sorted(folder.glob('*.py')):
        protected(source)
        py_compile.compile(str(source), doraise=True,
                           invalidation_mode=py_compile.PycInvalidationMode.CHECKED_HASH)


if __name__ == '__main__':
    if os.geteuid() != 0:
        raise SystemExit('Package configuration requires root')
    os.umask(0o022)
    for parent in ('/usr', '/usr/lib', '/usr/lib/dainet'):
        protected(Path(parent), directory=True)
    for name in ('runtime', 'desktop'):
        folder = Path('/usr/lib/dainet') / name
        if folder.exists() or folder.is_symlink():
            refresh(folder)
