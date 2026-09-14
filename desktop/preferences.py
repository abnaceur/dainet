"""Unprivileged, per-node desktop preferences. Never daemon configuration."""
import hashlib
import json
import os
from pathlib import Path
import stat
import tempfile

ACTIONS = ('ask', 'background', 'pause')

class Preferences:
    def __init__(self, config=None, directory=None):
        base = Path(directory or os.environ.get('XDG_CONFIG_HOME') or Path.home() / '.config')
        if not base.is_absolute():
            base = Path.home() / '.config'
        self.directory = base / 'dainet-desktop'
        identity = str(Path(config).absolute()) if config else 'installed-system-node'
        name = hashlib.sha256(identity.encode()).hexdigest()[:32]
        self.path = self.directory / (name + '.json')
        self.close_action = 'ask'
        self.warning = None
        try:
            self.check_directory()
            fd = os.open(self.path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
            with os.fdopen(fd, 'rb') as source:
                info = os.fstat(source.fileno())
                if not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid() or info.st_mode & 0o077:
                    raise ValueError('Unsafe preferences permissions')
                raw = source.read(4097)
                if len(raw) > 4096: raise ValueError('Preferences too large')
                value = json.loads(raw)
            if not isinstance(value, dict) or set(value) != {'version', 'close_action'} or type(value['version']) is not int or value['version'] != 1 or value['close_action'] not in ACTIONS:
                raise ValueError('Unsupported preferences')
            self.close_action = value['close_action']
        except FileNotFoundError:
            pass
        except (OSError, ValueError, TypeError):
            self.warning = 'Saved app preferences could not be read. Closing will ask what to do.'

    def check_directory(self):
        info = self.directory.lstat()
        if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid() or info.st_mode & 0o077:
            raise ValueError('App preferences directory must be private and owned by you')

    def save(self, action):
        if action not in ACTIONS:
            raise ValueError('Unknown close preference')
        self.directory.mkdir(mode=0o700, parents=True, exist_ok=True)
        self.check_directory()
        fd, name = tempfile.mkstemp(prefix='.preferences-', dir=self.directory)
        try:
            with os.fdopen(fd, 'w') as target:
                json.dump({'version': 1, 'close_action': action}, target)
                target.write('\n'); target.flush(); os.fsync(target.fileno())
            os.replace(name, self.path)
            directory_fd = os.open(self.directory, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            try: os.fsync(directory_fd)
            finally: os.close(directory_fd)
        finally:
            if os.path.exists(name): os.unlink(name)
        self.close_action = action
        self.warning = None
