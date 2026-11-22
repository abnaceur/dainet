"""Actual finite custody coordination against the parent campaign's live peers."""
import json, time, subprocess, sqlite3


def exercise(state, fixture, node_ids, management, cli, daemons, start, wait, binary, root, desktop, repair=False):
    progress={'scope':'same-host candidate development; not independent acceptance'}
    def record(phase, value):
        progress[phase]=value
        (state/'replica-progress.json').write_text(json.dumps(progress,indent=2)+'\n')
    before = management(0, 'credits')['public_account']
    terms = {'root': fixture['root'], 'chunks': [c['hash'] for c in fixture['chunks']],
             'providers': [node_ids[1].removeprefix('ed25519:')], 'slots': 1,
             'maximum_attempts': 2, 'maximum_debit': 80, 'attempt_debit': 40,
             'lease_seconds': 30, 'response_seconds': 15, 'duration_seconds': 3600}
    if repair: terms['providers'].append(node_ids[12].removeprefix('ed25519:'))
    preview = management(0, 'public-replica-preview', terms)
    assert management(0, 'public-replica-list')['policies'] == []
    assert management(0, 'public-requests')['requests'] == []
    try:
        management(0, 'public-replica-approve', dict(id=preview['id'], policy=preview['policy'], accept=False))
    except RuntimeError:
        pass
    else:
        raise AssertionError('unconfirmed replica consent accepted')
    approval = dict(id=preview['id'], policy=preview['policy'], accept=True)
    management(0, 'public-replica-approve', approval)
    management(0, 'public-replica-approve', approval)
    def status():
        return management(0, 'public-replica-status', {'id': preview['id']})
    def allocated():
        value = status()
        return value if value['attempts'] else None
    first = wait(allocated, 'first finite replica attempt', seconds=120)
    assert first['allocated_ceiling'] == 40 and len(first['attempts']) == 1, first
    # Crash the local coordinator after its atomic insertion. The normal requester
    # and custody peers must recover the SAME intent; no direct journal writes.
    daemons[0].kill(); daemons[0].wait(timeout=15)
    daemons[0] = start([binary/'dainetd', '--config', state/'node-0/config.toml'], 'node-0-replica-restarted')
    recovered = wait(status, 'replica consent restart')
    record('recovered',recovered)
    assert recovered['allocated_ceiling'] == 40 and recovered['attempts'][0]['intent'] == first['attempts'][0]['intent'], recovered
    def audit(intent):
        with sqlite3.connect('file:'+str(state/'node-0/jobs.sqlite3')+'?mode=ro',uri=True) as db:
            row=db.execute('SELECT reservation FROM settlement_closed WHERE intent=?',(bytes.fromhex(intent),)).fetchone()
        assert row, 'no retained finalized reservation'
        p=subprocess.run([str(binary/'examples/inspect-custody-settlement')],input=row[0].hex(),text=True,capture_output=True,check=True)
        value=json.loads(p.stdout)
        assert value['intent']==intent and value['provider_units']==fixture['bytes']*30 and 3<=value['paid_reviewers']<=4,value
        assert value['charged']==fixture['bytes']//32768+value['paid_reviewers'] and value['charged']+value['refunded']==10,value
        return value
    placement = None
    if repair:
        def provider_started():
            with sqlite3.connect('file:'+str(state/'node-1/public-finality.sqlite3')+'?mode=ro',uri=True) as db:
                return db.execute('SELECT count(*) FROM runtime_admissions WHERE intent=? AND role=1',(bytes.fromhex(first['attempts'][0]['intent']),)).fetchone()[0] == 1
        wait(provider_started, 'first custody one-use provider admission')
        management(0, 'pause')
        def first_terminal():
            value = status()
            return value if value['attempts'][0]['historical'] else None
        terminal = wait(first_terminal, 'first custody settlement while renewal paused', seconds=300)
        assert len(terminal['attempts']) == 1, terminal
        first_audit=audit(terminal['attempts'][0]['intent'])
        record('first_terminal',{'status':terminal,'audit':first_audit})
        assert terminal['attempts'][0]['charged']==first_audit['charged'],terminal
        initial_copy = cli(12, 'model', 'health', fixture['root'])
        assert initial_copy['verified_chunks'] == 0
        snapshot = management(12, 'snapshot')
        edit = {'version':1,'expected_revision':snapshot['saved_revision'],'enabled':True,'roots':[fixture['root']],
                'max_cycle_bytes':655400,'interval_seconds':5,'accept_restart':True}
        management(12, 'public-cache-apply', edit)
        daemons[12].terminate(); daemons[12].wait(timeout=15)
        daemons[12] = start([binary/'dainetd', '--config', state/'node-12/config.toml'], 'node-12-consenting-replacement')
        def copied():
            h = cli(12, 'model', 'health', fixture['root'])
            return h if h['verified_chunks'] == h['total_chunks'] else None
        repaired = wait(copied, 'consenting replacement actual peer byte repair', seconds=150)
        assert status()['allocated_ceiling'] == 40 and len(status()['attempts']) == 1
        record('replacement_copy',repaired)
        daemons[1].terminate(); daemons[1].wait(timeout=15)
        management(0, 'resume')
        placement = {'recipient':node_ids[12],'before':initial_copy,'after':repaired,'old_provider_stopped':True,
                     'renewal_pause_preserved_ceiling':True,'placement_bandwidth':'owner-consenting volunteer cache'}
    last = {}
    def finished():
        nonlocal last
        last = status()
        return len(last['attempts']) == 2 and all(a['historical'] for a in last['attempts'])
    wait(finished, 'two automatically funded custody rounds', seconds=600)
    outcomes = [management(0, 'public-request-status', {'intent': a['intent']}) for a in last['attempts']]
    audits=[audit(v['intent']) for v in outcomes]
    record('round_outcomes',{'outcomes':outcomes,'audits':audits})
    assert all(v['accepted'] and v['finality'] and v['charged']==a['charged'] and v['refunded']==a['refunded'] for v,a in zip(outcomes,audits)),outcomes
    if repair: assert last['attempts'][1]['provider'] == node_ids[12].removeprefix('ed25519:'), last
    assert last['allocated_ceiling'] == 80 and len({a['intent'] for a in last['attempts']}) == 2
    time.sleep(7)
    exhausted = status()
    assert exhausted['status'] == 'EXHAUSTED' and len(exhausted['attempts']) == 2, exhausted
    after = management(0, 'credits')['public_account']
    assert after['available'] == before['available'] - sum(v['charged'] for v in outcomes) and after['sequence'] == before['sequence'] + 2, after
    management(0, 'public-replica-stop', {'id': preview['id'], 'accept': True})
    stopped = status()
    assert stopped['stopped'] and stopped['allocated_ceiling'] == 80
    result = {'preview': preview, 'after_crash': recovered, 'exhausted': exhausted, 'outcomes': outcomes, 'settlement_lines':audits,
              'before': before, 'after': after, 'stopped': stopped, 'placement': placement}
    record('coordinator_complete',result)
    if desktop:
        p = subprocess.run(['/usr/bin/python3', str(root/'tests/public-replica-desktop.py'), str(state/'node-0/config.toml'), fixture['root'],
                            '--cli', str(binary/'dainet'), '--xvfb', str(root/'.build/xserver/root/usr/bin/Xvfb')], capture_output=True, text=True, timeout=240)
        if p.returncode:
            raise RuntimeError(p.stdout[-3000:] + p.stderr[-3000:])
        result['desktop'] = json.loads(p.stdout)
    return result
