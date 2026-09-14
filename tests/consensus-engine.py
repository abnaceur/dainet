#!/usr/bin/env python3
"""Actual pinned CometBFT/ABCI integration, isolated loopback processes.
Not independent operators, public-network, hardware or audit evidence.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import select
import shutil
import socket
import subprocess
import tempfile
import time
import urllib.request
import urllib.error
from consensus_links import Links

ROOT = Path(__file__).resolve().parents[1]


def wait(check, label, timeout=45):
    end = time.monotonic() + timeout
    error = None
    while time.monotonic() < end:
        try:
            value = check()
            if value:
                return value
        except (OSError, ValueError, KeyError, subprocess.SubprocessError) as exc:
            error = exc
        time.sleep(0.2)
    raise AssertionError(f"timeout: {label}: {error}")


def client_json(client, seconds=30):
    """Read exactly one bounded child response without blocking on a partial line."""
    descriptor = client.stdout.fileno()
    os.set_blocking(descriptor, False)
    data = bytearray()
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        ready, _, _ = select.select([descriptor], [], [], .2)
        if not ready:
            continue
        chunk = os.read(descriptor, 4097-len(data))
        assert chunk, "start client closed before a response; inspect start-client.log"
        data.extend(chunk)
        assert len(data) <= 4096, "start client response bound"
        if b"\n" in data:
            assert data.endswith(b"\n") and data.count(b"\n") == 1, "unexpected child frames"
            return json.loads(data)
    raise AssertionError("start client response deadline; inspect start-client.log")


def port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def configure(path, changes):
    section = ""
    lines = []
    found = set()
    for line in path.read_text().splitlines():
        match = re.fullmatch(r"\[([^]]+)\]", line)
        if match:
            section = match[1]
        match = re.match(r"([a-z_]+)\s*=", line)
        key = (section, match[1]) if match else None
        if key in changes:
            line = f"{key[1]} = {json.dumps(changes[key])}"
            found.add(key)
        lines.append(line)
    assert found == set(changes), set(changes) - found
    path.write_text("\n".join(lines) + "\n")


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--partition-start", action="store_true", help="withhold quorum after local signing and reject cached pre-start proof")
    parser.add_argument("--partitioned", action="store_true", help="cut actual loopback P2P links into two validator minorities")
    parser.add_argument("--ordered-start", action="store_true", help="exercise explicit v4 start nonce proof and bounded cancellation")
    parser.add_argument("--combined", action="store_true", help="exercise atomic governance and credit history")
    parser.add_argument("--adapter", type=Path, default=ROOT / "target/debug/dainet-consensus-adapter")
    parser.add_argument("--driver", type=Path, default=ROOT / "target/debug/examples/governance-driver")
    parser.add_argument("--verifier", type=Path)
    parser.add_argument("--start-client", type=Path, help="two-phase local nonce client, controlled tests only")
    parser.add_argument("--client-signs-start", action="store_true", help="sign from witnessed account proof and durable local sequence reservation")
    parser.add_argument("--start-client-execute", action="store_true", help="actual installed CPU execution through the two-phase VM client")
    parser.add_argument("--runtime-verifier", type=Path, help="optional actual installed CPU executor, controlled VM only")
    parser.add_argument("--evidence", type=Path, default=ROOT / ".build/consensus-engine-evidence")
    args = parser.parse_args()
    if args.runtime_verifier and (not args.combined or not os.environ.get("DAINET_ENGINE_WORK_SPEC")):
        parser.error("runtime verifier requires combined application and explicit executable test spec")
    if args.ordered_start and (not args.combined or args.runtime_verifier):
        parser.error("--ordered-start requires --combined; use --start-client for ordered runtime integration")
    if args.start_client and not args.ordered_start:
        parser.error("--start-client requires --ordered-start")
    if args.client_signs_start and not args.start_client:
        parser.error("--client-signs-start requires --start-client")
    if args.start_client_execute and (not args.start_client or not os.environ.get("DAINET_ENGINE_WORK_SPEC")):
        parser.error("start client execution requires the controlled installed-work specification")
    if args.partition_start and not (args.partitioned and args.client_signs_start and args.verifier):
        parser.error("--partition-start requires --partitioned, --client-signs-start and --verifier")
    if args.partitioned and not args.combined:
        parser.error("--partitioned requires --combined")
    args.engine = args.engine.resolve()
    args.adapter = args.adapter.resolve()
    args.driver = args.driver.resolve()
    if args.verifier:
        args.verifier = args.verifier.resolve()
    for binary in (args.engine, args.adapter, args.driver):
        assert binary.is_file(), binary
    # Unique state and keys; never use an installed node's state.
    work = Path(tempfile.mkdtemp(prefix="dainet-bft-"))
    args.evidence.mkdir(parents=True, exist_ok=True)
    logs = []
    clients = []
    engines = {}
    apps = {}
    homes = [work / str(i) for i in range(5)]
    rpc = [port() for _ in homes]
    p2p = [port() for _ in homes]
    links = Links(p2p) if args.partitioned else None
    seeds = []
    pubkeys = []
    nodeids = []
    genesis_file = work / "governance.pb"

    def command(argv):
        argv = [str(a) for a in argv]
        if args.combined and argv[0] == str(args.driver):
            argv[1:1] = ["--combined"] + (["--ordered-start"] if args.ordered_start else [])
        return subprocess.check_output(argv, text=True, timeout=15)

    def api(i, method):
        try:
            response = urllib.request.urlopen(f"http://127.0.0.1:{rpc[i]}/{method}", timeout=3)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            data = response.read(1_048_577)
        assert len(data) <= 1_048_576
        decoded = json.loads(data)
        if "error" in decoded:
            raise ValueError(decoded["error"])
        return decoded["result"]

    def height(i=0):
        return int(api(i, "status")["sync_info"]["latest_block_height"])

    def state(i=0):
        return json.loads(command([args.driver, "state", genesis_file, homes[i] / "app.db"]))

    def start_app(i):
        endpoint = homes[i] / "abci.sock"
        # Only our stopped test app's known socket, under fresh private tempdir.
        if endpoint.exists():
            endpoint.unlink()
        log = open(args.evidence / f"app-{i}.log", "ab")
        logs.append(log)
        apps[i] = subprocess.Popen([str(args.adapter)] + (["--combined"] if args.combined else []) + [str(genesis_file), str(homes[i] / "app.db"), str(endpoint)], stdout=log, stderr=log)
        wait(endpoint.exists, f"ABCI {i}")

    def start_engine(i):
        log = open(args.evidence / f"engine-{i}.log", "ab")
        logs.append(log)
        engines[i] = subprocess.Popen([str(args.engine), "start", "--home", str(homes[i])], stdout=log, stderr=log)

    def stop(process):
        process.terminate()
        try:
            process.wait(10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(5)

    def broadcast(i, tx):
        result = api(i, "broadcast_tx_commit?tx=0x" + tx)
        assert result["check_tx"]["code"] == 0, result
        assert result["tx_result"]["code"] == 0, result
        return int(result["height"])

    try:
        for i, home in enumerate(homes):
            home.mkdir(mode=0o700)
            command([args.engine, "init", "--home", home])
            key = json.loads((home / "config/priv_validator_key.json").read_text())
            seed = home / "governance.key"
            seed.write_bytes(base64.b64decode(key["priv_key"]["value"])[:32])
            seed.chmod(0o600)
            seeds.append(seed)
            pubkeys.append(key["pub_key"])
            nodeids.append(command([args.engine, "show-node-id", "--home", home]).strip())
        network = json.loads(command([args.driver, "init", genesis_file, *seeds[:4]]))
        genesis = json.loads((homes[0] / "config/genesis.json").read_text())
        genesis["chain_id"] = network["chain_id"]
        genesis["initial_height"] = "1"
        genesis["validators"] = [{"address": hashlib.sha256(base64.b64decode(key["value"])).hexdigest()[:40].upper(),
                                  "pub_key": key, "power": "1", "name": f"local-test-{i}"} for i, key in enumerate(pubkeys[:4])]
        genesis["app_state"] = {"application_genesis" if args.combined else "governance_genesis": genesis_file.read_bytes().hex()}
        genesis["consensus_params"]["block"]["max_bytes"] = "524288"
        genesis["consensus_params"]["evidence"]["max_bytes"] = "65536"
        genesis["consensus_params"]["evidence"]["max_age_num_blocks"] = "1000"
        for i, home in enumerate(homes):
            (home / "config/genesis.json").write_text(json.dumps(genesis))
            configure(home / "config/config.toml", {
                ("", "proxy_app"): f"unix://{home}/abci.sock", ("", "log_level"): "error",
                ("rpc", "laddr"): f"tcp://127.0.0.1:{rpc[i]}",
                ("p2p", "laddr"): f"tcp://127.0.0.1:{p2p[i]}",
                ("p2p", "persistent_peers"): ",".join(f"{nodeids[j]}@127.0.0.1:{links.port(i, j) if links else p2p[j]}" for j in range(5) if i != j),
                ("p2p", "persistent_peers_max_dial_period"): "1s",
                ("p2p", "addr_book_strict"): False, ("p2p", "allow_duplicate_ip"): True, ("p2p", "pex"): False,
                ("mempool", "size"): 128, ("mempool", "max_txs_bytes"): 1_048_576, ("mempool", "max_tx_bytes"): 4096,
                ("consensus", "timeout_commit"): "500ms", ("consensus", "timeout_propose"): "2s",
                ("consensus", "timeout_prevote"): "500ms", ("consensus", "timeout_precommit"): "500ms",
            })
            start_app(i)
        for i in range(5):
            start_engine(i)
        wait(lambda: min(height(i) for i in range(5)) >= 4, "all real engines commit")
        print("REAL_COMET_ABCI_GENESIS_AND_REPLICATION_PASS", flush=True)
        if links:
            links.cut({0, 1, 4})  # observer 4 has no vote; exactly 2/4 per side
        else:
            stop(engines[2]); stop(engines[3])
        time.sleep(3)
        halted = height()
        other_halted = height(2) if links else None
        time.sleep(3)
        assert height() == halted, "minority advanced without quorum"
        if links:
            assert height(2) == other_halted, "other partition advanced without quorum"
            assert all(engine.poll() is None for engine in engines.values()), "partition test stopped an engine"
        spends = []
        work_offers = []
        if args.combined:
            assert state()["payer_available"] == 100
            for entry, identifier in ((0, 11), (2 if links else 1, 12)):
                spend = json.loads(command([args.driver, "spend", genesis_file, homes[entry] / "app.db", identifier]))
                api(entry, "broadcast_tx_async?tx=0x" + spend["tx"])
                spends.append(spend["tx"])
                work_offers.append(spend)
            time.sleep(2)
            assert height() == halted
            assert state(0)["payer_available"] == state(2 if links else 1)["payer_available"] == 100
            if links:
                assert height(2) == other_halted
                print("REAL_COMET_TWO_TWO_COMMUNICATION_PARTITION_NO_SPEND_PASS (controlled loopback)", flush=True)
            print("REAL_COMET_UNAVAILABLE_QUORUM_CANNOT_AUTHORIZE_COMPETING_SPENDS_PASS", flush=True)
        if links:
            links.heal()
        else:
            start_engine(2); start_engine(3)
        wait(lambda: min(height(i) for i in range(4)) > halted + 2, "quorum recovery")
        print("REAL_COMET_QUORUM_LOSS_HALTS_AND_RESTORATION_RECOVERS_PASS", flush=True)
        if args.combined:
            wait(lambda: all(state(i)["payer_available"] == 40 for i in range(5)), "one of two competing holds commits")
            holds = state()["holds"]
            assert sum(h is not None for h in holds) == 1
            winner = 11 if holds[0] is not None else 12
            for tx in spends:
                try:
                    assert api(0, "broadcast_tx_sync?tx=0x" + tx)["code"] != 0
                except ValueError as error:
                    # Comet returns this duplicate at the RPC/cache layer before
                    # calling CheckTx; unrelated HTTP/RPC errors must fail.
                    assert error.args[0].get("data") == "tx already exists in cache", error
            assert state()["payer_available"] == 40
            def capture_work(start_offer=None, anchor_override=None, signing=False):
                # Capture a live funded hold before cancellation. Test trust is
                # explicit, with header inputs from two actual controlled engines.
                anchor = height() - 1 if anchor_override is None else anchor_override
                started = time.time_ns()
                fresh_after = max(anchor + 3, height() + 2)
                wait(lambda: height() >= fresh_after, "fresh work-authorization successor")
                offer = work_offers[0 if winner == 11 else 1]
                for attempt in range(20):
                    response = api(0, f"abci_query?path=%22/dainet/hold/v1%22&data=0x{(bytes([winner])*32).hex()}&prove=true")["response"]
                    assert response["code"] == 0, response
                    if not signing: break
                    account = api(0, f'abci_query?path=%22/dainet/account/v1%22&data=0x{offer["provider"]}&height={response["height"]}&prove=true')["response"]
                    if account["code"] == 0 and account["height"] == response["height"]: break
                else: raise AssertionError("same-height account/hold capture exhausted")
                last = int(response["height"]) + 1
                assert 1 <= last-anchor < 16, "bounded work header capture"
                wait(lambda: min(height(0), height(1)) > last, "work proof anchoring header")
                offer = work_offers[0 if winner == 11 else 1]
                work_proof = {k: offer[k] for k in ("policy", "prompt", "intent", "payer")}
                if start_offer:
                    work_proof["start"] = start_offer["start"]
                if signing:
                    work_proof["signing"] = {"genesis":genesis_file.read_bytes().hex(),"account":account["value"]}
                work_proof.update(started_unix_nanos=started, blocks=[], witness_blocks=[], inclusion=response["value"])
                for h in range(anchor, last+1):
                    for peer, target in ((0, "blocks"), (1, "witness_blocks")):
                        def members(at):
                            result = api(peer, f"validators?height={at}&per_page=100")
                            return {"validators": result["validators"], "proposer": None,
                                    "total_voting_power": str(sum(int(v["voting_power"]) for v in result["validators"]))}
                        work_proof[target].append({"signed_header":api(peer, f"commit?height={h}")["signed_header"],
                            "validator_set":members(h), "next_validator_set":members(h+1), "provider":nodeids[peer]})
                work_proof["finished_unix_nanos"] = time.time_ns()
                return work_proof
            work_file = args.evidence / "funded-work.json"
            client = None
            prepared = None
            before_work = None
            if args.start_client:
                before_work = capture_work(signing=args.client_signs_start)
                before_path = args.evidence / "funded-before-start.json"
                before_path.write_text(json.dumps(before_work, indent=2)+"\n")
                client_log = open(args.evidence / "start-client.log", "wb"); logs.append(client_log)
                sign_key = Path("/var/lib/dainet/identity.key") if os.environ.get("DAINET_ENGINE_WORK_SPEC") else genesis_file.parent / "provider.key"
                client = subprocess.Popen([str(args.start_client.resolve())] + (["--execute"] if args.start_client_execute else []) + (["--sign-start", str(sign_key)] if args.client_signs_start else []) + [str(before_path), str(work_file)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=client_log)
                clients.append(client)
                prepared = client_json(client)
                assert set(prepared) == {"start", "tx"} and isinstance(prepared["start"], str) and re.fullmatch(r"[0-9a-f]{2,4096}", prepared["start"]), prepared
            start_offer = None
            if args.ordered_start:
                if args.client_signs_start:
                    assert isinstance(prepared.get("tx"), str) and re.fullmatch(r"[0-9a-f]{2,8192}", prepared["tx"]), "bounded local signed start missing"
                    start_offer = {"start":prepared["start"],"tx":prepared["tx"]}
                else:
                    start_command = [args.driver, "start-credit", genesis_file, homes[0] / "app.db", winner]
                    if prepared:
                        start_command.append(prepared["start"])
                    start_offer = json.loads(command(start_command))
                if prepared:
                    assert start_offer["start"] == prepared["start"], "signer changed local nonce request"
                if args.partition_start:
                    links.cut({0, 1, 4})
                    time.sleep(3)
                    stopped = [height(i) for i in range(5)]
                    time.sleep(3)
                    assert [height(i) for i in range(5)] == stopped, "start partition advanced without quorum"
                    api(0, "broadcast_tx_async?tx=0x" + start_offer["tx"])
                    time.sleep(2)
                    assert [height(i) for i in range(5)] == stopped
                    assert all(engine.poll() is None for engine in engines.values()), "partition stopped an engine"
                    for i in range(5):
                        snapshot = state(i)
                        assert snapshot["payer_available"] == 40
                        assert not snapshot["holds"][winner-11]["started"]
                        assert not snapshot["holds"][winner-11]["cancelled"]
                    stale = {k:v for k,v in before_work.items() if k != "signing"}
                    stale["start"] = prepared["start"]
                    stale_file = args.evidence / "uncommitted-start.json"
                    stale_file.write_text(json.dumps(stale, indent=2)+"\n")
                    rejected = subprocess.run([str(args.verifier.with_name("verify-work-fixture")), str(stale_file)], text=True, capture_output=True, timeout=20)
                    assert rejected.returncode != 0 and "start not committed" in rejected.stderr, rejected
                    (args.evidence / "uncommitted-start-rejection.log").write_text(rejected.stdout + rejected.stderr)
                    assert client.poll() is None, "client did not retain pending ticket"
                    print("REAL_COMET_TWO_TWO_START_PARTITION_NO_GRANT_OR_REFUND_PASS (controlled loopback)", flush=True)
                    links.heal()
                else:
                    broadcast(0, start_offer["tx"])
                wait(lambda: all(state(i)["holds"][winner-11]["started"] for i in range(5)), "ordered provider start convergence")
                print("REAL_COMET_ORDERED_PROVIDER_START_PASS", flush=True)
                cancel = json.loads(command([args.driver, "cancel-credit", genesis_file, homes[0] / "app.db", winner]))
                broadcast(0, cancel["tx"])
                wait(lambda: all(state(i)["holds"][winner-11]["cancelled"] for i in range(5)), "cancellation retains committed start")
                assert state()["payer_available"] == 40, "cancellation released started funds"
            anchor = int(before_work["blocks"][-1]["signed_header"]["header"]["height"]) if before_work else None
            work_proof = capture_work(start_offer, anchor)
            work_file.write_text(json.dumps(work_proof, indent=2)+"\n")
            if args.verifier:
                subprocess.run([str(args.verifier.with_name("verify-work-fixture")), str(work_file)], check=True, timeout=20)
            if args.runtime_verifier:
                subprocess.run([str(args.runtime_verifier.resolve()), str(work_file)], check=True, timeout=150)
            if client:
                client.stdin.write(b"confirm\n"); client.stdin.close()
                response = client_json(client, seconds=150 if args.start_client_execute else 30)
                assert response["admitted"] is True and response["executed"] == args.start_client_execute and response["work_rewards_issued"] is False, response
                assert re.fullmatch(r"[0-9a-f]{64}", response["start_nonce"]), response
                assert client.wait(timeout=10) == 0, "start client failed; inspect start-client.log"
                (args.evidence / "start-client-result.json").write_text(json.dumps(response, indent=2)+"\n")
                print("REAL_ENGINE_LOCAL_NONCE_CONSUMED_START_GRANT_PASS", flush=True)
                if args.client_signs_start:
                    print("REAL_ENGINE_CLIENT_SIGNED_START_SEQUENCE_RESERVATION_PASS", flush=True)
                if args.start_client_execute:
                    assert re.fullmatch(r"[0-9a-f]{64}", response["result_commitment"]), response
                    print("REAL_ENGINE_LOCAL_NONCE_ACTUAL_REFERENCE_EXECUTION_AND_RERUN_PASS", flush=True)
            # Cancellation uses finalized ordering; no local timeout frees escrow.
            if not args.ordered_start:
                cancel = json.loads(command([args.driver, "cancel-credit", genesis_file, homes[0] / "app.db", winner]))
                broadcast(0, cancel["tx"])
            if args.ordered_start:
                wait(lambda: all(state(i)["holds"][winner-11]["started"] for i in range(5)), "start retained after cancellation")
            wait(lambda: all(state(i)["payer_available"] == 100 for i in range(5)), "cancellation/refund convergence", timeout=200 if args.start_client_execute else 120 if args.ordered_start else 45)
            if args.ordered_start:
                print("REAL_COMET_STARTED_WORK_BOUNDED_CANCEL_REFUND_PASS", flush=True)
            print("REAL_COMET_CONCURRENT_SPEND_REPLAY_AND_ORDERED_REFUND_PASS", flush=True)
        # Corrupt/unauthenticated transactions are rejected before entering mempool.
        rejected = api(0, "broadcast_tx_sync?tx=0x0102")
        assert rejected["code"] != 0
        proposal = json.loads(command([args.driver, "propose", genesis_file, homes[0] / "app.db", seeds[0], seeds[4]]))
        broadcast(0, proposal["tx"])
        pending = wait(lambda: next((p for p in state()["pending"] if p["id"] == proposal["proposal_id"]), None), "pending admission")
        wait(lambda: state()["height"] >= pending["start"], "review period")
        for i in range(3):
            vote = json.loads(command([args.driver, "vote", genesis_file, homes[0] / "app.db", seeds[i], proposal["proposal_id"]]))
            broadcast(0, vote["tx"])
        wait(lambda: min(state(i)["epoch"] for i in range(5)) == 1, "governed membership activation", 60)
        if args.combined:
            assert all(state(i)["verification_epoch"] == 1 for i in range(5))
            print("REAL_COMET_GOVERNED_WORK_AUTHORITY_ROTATION_PASS", flush=True)
        # Journal stores first state with new epoch; no arbitrary sleep guesses H.
        import sqlite3
        with sqlite3.connect(homes[0] / "app.db") as db:
            # Root at application activation is visible in ABCI response indexed by engine.
            current = state()["height"]
        activation = None
        for h in range(max(1, pending["activation"] - 1), current + 1):
            if int(api(0, f"validators?height={h}&per_page=100")["total"]) == 5:
                activation = h - 2
                break
        if activation is None:
            wait(lambda: height() >= pending["activation"] + 3, "validator offset headers")
            activation = pending["activation"]
        assert activation == pending["activation"], (activation, pending)
        wait(lambda: height() >= activation + 4, "new validator participation")
        assert int(api(0, f"validators?height={activation}&per_page=100")["total"]) == 4
        assert int(api(0, f"validators?height={activation+1}&per_page=100")["total"]) == 4
        assert int(api(0, f"validators?height={activation+2}&per_page=100")["total"]) == 5
        print("REAL_COMET_GOVERNED_ADMISSION_H_PLUS_TWO_PASS", flush=True)
        # All application roots must match consensus headers at the next height.
        for h in (activation, activation+1, activation+2):
            with sqlite3.connect(homes[0] / "app.db") as db:
                root = db.execute("SELECT root FROM blocks WHERE height=?", (h,)).fetchone()[0].hex().upper()
            header = api(0, f"commit?height={h+1}")["signed_header"]["header"]
            assert header["app_hash"] == root, (h, header["app_hash"], root)
        print("REAL_COMET_APP_ROOT_H_PLUS_ONE_PASS", flush=True)
        # The local full-node fixture pins its checkpoint explicitly. An RPC
        # response alone is never a production trust source.
        proof = {"chain_id": network["chain_id"], "checkpoint_height": activation,
                 "checkpoint_hash": api(0, f"commit?height={activation}")["signed_header"]["commit"]["block_id"]["hash"],
                 "now_unix_seconds": int(time.time()), "blocks": [], "witness_blocks": [], "expected_roots": [], "application_genesis_id":network.get("application_genesis_id"), "state_proofs": []}
        last_header = activation + 3
        if args.combined:
            for kind, key in (("account", state()["payer_key"]), ("hold", bytes([winner])*32)):
                if isinstance(key, bytes):
                    key = key.hex()
                response = api(0, f"abci_query?path=%22/dainet/{kind}/v1%22&data=0x{key}&prove=true")["response"]
                assert response["code"] == 0, response
                proof_height = int(response["height"])
                proof["state_proofs"].append({"kind":kind,"key":key,"height":proof_height,"value":response["value"]})
                last_header = max(last_header, proof_height + 1)
            wait(lambda: min(height(0),height(1)) >= last_header+1, "proof-anchoring headers")
            assert last_header-activation < 16, "bounded proof fixture"
        for h in range(activation, last_header + 1):
            def validator_set(at, peer=0):
                result = api(peer, f"validators?height={at}&per_page=100")
                return {"validators": result["validators"], "proposer": None,
                        "total_voting_power": str(sum(int(v["voting_power"]) for v in result["validators"]))}
            proof["blocks"].append({"signed_header": api(0, f"commit?height={h}")["signed_header"],
                "validator_set": validator_set(h), "next_validator_set": validator_set(h + 1),
                "provider": nodeids[0]})
            proof["witness_blocks"].append({"signed_header": api(1, f"commit?height={h}")["signed_header"],
                "validator_set": validator_set(h, 1), "next_validator_set": validator_set(h + 1, 1),
                "provider": nodeids[1]})
            with sqlite3.connect(homes[0] / "app.db") as db:
                root = db.execute("SELECT root FROM blocks WHERE height=?", (h-1,)).fetchone()[0].hex().upper()
            proof["expected_roots"].append({"state_height": h-1, "root": root})
        (args.evidence / "signed-headers.json").write_text(json.dumps(proof, indent=2) + "\n")
        before = height()
        stop(engines[0]); stop(apps[0])
        start_app(0); start_engine(0)
        wait(lambda: height(0) > before+2 and state(0)["epoch"] == 1, "app and engine durable restart")
        print("REAL_COMET_APPLICATION_AND_ENGINE_RESTART_PASS", flush=True)
        if args.verifier:
            subprocess.run([str(args.verifier), str(args.evidence / "signed-headers.json")], check=True, timeout=20)
        (args.evidence / "result.json").write_text(json.dumps({"scope":"five controlled loopback processes, not independent public operators", "combined_application":args.combined,"ordered_start_rules":args.ordered_start,"local_nonce_client":bool(args.start_client),"client_signed_start":args.client_signs_start,"actual_started_execution":args.start_client_execute,"communication_partition":args.partitioned,"start_communication_partition":args.partition_start,
            "chain_id":network["chain_id"], "activation":activation, "final_height":height(),
            "engine_sha256":hashlib.sha256(args.engine.read_bytes()).hexdigest()},indent=2)+"\n")
    finally:
        for proc in list(engines.values()) + list(apps.values()) + clients:
            if proc.poll() is None:
                stop(proc)
        for client in clients:
            client.stdin.close(); client.stdout.close()
        if links:
            links.close()
        for log in logs:
            log.close()
        shutil.rmtree(work)


if __name__ == "__main__":
    run()
