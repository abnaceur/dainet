#!/usr/bin/env python3
"""Bounded tracked-source credential/artifact hygiene; prints paths, never matches."""
from pathlib import Path
import re
import subprocess
root=Path(__file__).resolve().parent.parent
patterns=[rb'-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----',rb'gh[pousr]_[A-Za-z0-9]{30,}',rb'AKIA[A-Z0-9]{16}',rb'sk-ant-[A-Za-z0-9_-]{40,}']
failures=[]
for raw in subprocess.check_output(['git','ls-files','-z','-co','--exclude-standard'],cwd=root).split(b'\0'):
    if not raw:continue
    path=Path(raw.decode());full=root/path
    if path.parts[0] in ('.build','target','dist') or path.name in ('.env','identity.key','api.token'):
        failures.append(str(path));continue
    data=full.read_bytes()
    if any(re.search(p,data) for p in patterns):failures.append(str(path))
if failures:raise SystemExit('Potential credential/artifact exposure; review paths without printing secrets: '+', '.join(failures))
print('WORKSPACE_SOURCE_CREDENTIAL_HYGIENE_GATE_PASS (tracked and untracked source; pattern scan, not exhaustive secret detection)')
