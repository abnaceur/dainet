#!/usr/bin/python3
"""Installed update service in a disposable VM with a disposable release key."""
import json
import os
from pathlib import Path
import pwd
import subprocess
import sys
import time

assert os.geteuid() == 0 and Path('/run/systemd/system').exists()
ROOT = Path('/tmp/dainet-test')
sys.path.insert(0, '/usr/lib/dainet/desktop')
import updates

package = ROOT / ('dainet_' + sys.argv[1] + '+upgrade_amd64.deb')
user = pwd.getpwnam('tester')
helper = '/usr/lib/dainet/desktop/update-helper.py'
os.environ['PKEXEC_UID'] = str(user.pw_uid)
arguments = json.loads(subprocess.check_output([
    'runuser', '-u', user.pw_name, '--', 'python3', '-c',
    'import sys,json;sys.path.insert(0,"/usr/lib/dainet/desktop");import updates;print(json.dumps(updates.import_download(sys.argv[1])))', str(package)], text=True))

def reject(arguments):
    try:
        updates.execute('update-install', arguments)
    except (ValueError, OSError):
        return
    raise AssertionError('Unconfirmed/stale update accepted')

assert not updates.KEYRING.exists(), 'Never replace an existing release authority'
try:
    updates.execute('update-plan', arguments)
except ValueError as error:
    assert 'No trusted release key' in str(error)
else:
    raise AssertionError('Update trusted a key supplied only by its download')
base = ROOT / ('dainet_' + sys.argv[1] + '_amd64.deb')
subprocess.run(['python3', ROOT / 'install.py', base, '--version', sys.argv[1],
                '--keyring', ROOT / 'test-release.gpg', '--offline', '--trust-for-updates'], check=True)
assert updates.KEYRING.read_bytes() == (ROOT / 'test-release.gpg').read_bytes()
rule = Path('/etc/polkit-1/rules.d/49-dainet-update-test.rules')
legacy = Path('/etc/polkit-1/localauthority/50-local.d')
if legacy.is_dir() and not rule.parent.exists():
    rule = legacy / '49-dainet-update-test.pkla'
assert not rule.exists()
try:
    plan = updates.execute('update-plan', arguments)
    request = {**arguments, 'plan_sha256': plan['plan_sha256'], 'accept_install': True}
    reject({**request, 'accept_install': False})
    reject({**request, 'plan_sha256': '0' * 64})
    reject({**request, 'keyring': str(ROOT / 'test-release.gpg')})
    envelope = {'version': 1, 'id': 1, 'operation': 'update-install', 'arguments': request}
    raw = json.dumps(envelope) + '\n'
    generic = subprocess.run(['/usr/lib/dainet/desktop/privileged-helper.py'], input=raw,
                             text=True, capture_output=True, timeout=15)
    assert json.loads(generic.stdout)['error']['code'] == 'separate_authorization_required'
    unauthorized = subprocess.run(['runuser', '-u', 'nobody', '--', 'pkexec', '--disable-internal-agent', helper],
                                  input=raw, text=True, capture_output=True, timeout=15)
    assert unauthorized.returncode != 0
    if rule.suffix == '.pkla':
        rule.write_text('[Disposable update fixture]\nIdentity=unix-user:tester\nAction=org.dainet.desktop.update-install\nResultAny=yes\nResultInactive=yes\nResultActive=yes\n')
    else:
        rule.write_text('polkit.addRule(function(action, subject) { if (action.id == "org.dainet.desktop.update-install" && subject.user == "tester") return polkit.Result.YES; });\n')
    rule.chmod(0o644)
    # Actual pkexec/Polkit with scoped fixture policy, not a password-dialog test.
    time.sleep(1)
    installed = subprocess.run(['runuser', '-u', user.pw_name, '--', 'pkexec', '--disable-internal-agent', helper],
                               input=raw, text=True, capture_output=True, timeout=120)
    assert installed.returncode == 0, installed.stderr
    response = json.loads(installed.stdout)
    assert response['ok'] and response['result']['started'], response
    deadline = time.monotonic() + 300
    while time.monotonic() < deadline:
        state = updates.status()
        if state['phase'] == 'failed':
            raise AssertionError(state)
        if state['phase'] == 'completed' and not state['active']:
            break
        time.sleep(.5)
    else:
        raise AssertionError('Installed update did not complete after helper disconnected')
    assert updates.installed_version() == plan['target_version']
    assert subprocess.run(['systemctl', 'is-active', '--quiet', 'dainet-runtime.service']).returncode != 0
    reject(request)  # Replaying the exact signed package cannot downgrade/reinstall.
    print('INSTALLED_DESKTOP_UPDATE_SIGNATURE_REVIEW_POLKIT_DISCONNECT_PASS', flush=True)
    print('Scope: disposable development signature and VM; no production custody or human password-dialog evidence', flush=True)
finally:
    rule.unlink(missing_ok=True)
    updates.KEYRING.unlink(missing_ok=True)
