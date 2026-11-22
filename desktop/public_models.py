"""Confirmed peer download; content, admission and spending remain node decisions."""
import json


def download(arguments, cli, config, cancelled=lambda:False):
    from bridge import bounded_run

    def command(*args, timeout=30, body=''):
        reply = bounded_run([cli, '--config', config, *args], body, timeout, cancelled=cancelled)
        if reply.returncode:
            raise ValueError((reply.stderr or 'Model operation failed')[-1024:])
        return json.loads(reply.stdout)

    def current():
        reply = command('management', 'public-model-select', body=json.dumps({'assignment':arguments['assignment']}))
        if not reply.get('ok'):
            raise ValueError(reply.get('error', {}).get('message', 'Fresh model policy unavailable'))
        value = reply['result']
        if any(value[key] != arguments[key] for key in ('root', 'assignment', 'profile_fingerprint')):
            raise ValueError('Governed model or network changed; review a fresh download plan')
        if value['total_size'] != arguments['maximum_bytes']:
            raise ValueError('Model size differs from the confirmed download')
        return value

    before = current()
    # Restrict transfer to the peers the owner actually reviewed. Discovery may
    # change, but it cannot silently enlarge this approved source set.
    peers = [peer for peer in arguments['providers'] if peer in before['providers']]
    if not peers:
        raise ValueError('Reviewed model peers are unavailable; refresh the download plan')
    sources = ','.join(peers)
    fetched = command('model', 'fetch', arguments['root'], sources, timeout=600)
    if fetched.get('root') != arguments['root']:
        raise ValueError('Downloaded model identity mismatch')
    admission = command('model', 'sync', arguments['root'], sources, timeout=60)
    current()  # Fail closed if assignment was revoked/replaced during transfer.
    return {'root': arguments['root'], 'verified': True,
            'admission': admission.get('state', 'unavailable'),
            'download_charge': 0, 'execution_authorized': False}
