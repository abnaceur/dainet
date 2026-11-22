"""Read-only exact fee inspection for controlled transfer/custody campaigns.
The retained bytes alone do not establish finality; callers also require the
real daemon's finalized outcome. No mocked outcomes or fixed vote count.
"""
import json
from pathlib import Path
import sqlite3
import subprocess


def inspect(config, binary, intent, provider_units, provider_charge):
    # These fixtures place their config and journal in the same private directory.
    path = Path(config).resolve().parent / 'jobs.sqlite3'
    with sqlite3.connect('file:' + str(path) + '?mode=ro', uri=True) as db:
        row = db.execute('SELECT reservation FROM settlement_closed WHERE intent=?',
                         (bytes.fromhex(intent),)).fetchone()
    assert row, 'missing retained finalized reservation'
    response = subprocess.run([str(Path(binary) / 'examples/inspect-custody-settlement')],
                              input=row[0].hex(), text=True, capture_output=True,
                              timeout=15, check=True)
    value = json.loads(response.stdout)
    assert value['intent'] == intent and value['provider_units'] == provider_units, value
    assert 3 <= value['paid_reviewers'] <= 4, value
    assert value['charged'] == provider_charge + value['paid_reviewers'], value
    assert sum(line['charged'] for line in value['lines']) == value['charged'], value
    assert sum(line['charged'] for line in value['lines'] if line['role'] == 1) == provider_charge, value
    return value
