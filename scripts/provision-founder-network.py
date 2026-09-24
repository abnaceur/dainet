#!/usr/bin/env python3
"""Provision a one-host, four-validator peer-only public-network candidate."""
import argparse
import base64
import hashlib
import ipaddress
import json
import os
from pathlib import Path
import re
import secrets
import socket
import subprocess
import time
import urllib.parse
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
COMPOSE = ROOT / "deploy/founder-network/compose.yml"
ENGINE = ROOT / ".build/tools/cometbft-v0.38.25"
TARGET = ROOT / "target/x86_64-unknown-linux-musl/release"
CLI = TARGET / "dainet"
BOOTSTRAP = TARGET / "dainet-public-bootstrap"
PROFILE = TARGET / "dainet-profile-generate"
PORTS = [30401, 30402, 30403, 30404, 26661, 26662, 26663, 26664, 26701, 26702, 26703, 26704]


def run(argv, *, env=None, capture=True, timeout=180):
    result = subprocess.run(
        [str(item) for item in argv],
        check=True,
        text=True,
        stdout=subprocess.PIPE if capture else None,
        stderr=None,
        env=env,
        timeout=timeout,
    )
    return result.stdout.strip() if capture else ""


def json_command(argv, **kwargs):
    return json.loads(run(argv, **kwargs))


def write_new(path, data, mode=0o600):
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL
    descriptor = os.open(path, flags, mode)
    try:
        with os.fdopen(descriptor, "w") as output:
            output.write(data)
            output.flush()
            os.fsync(output.fileno())
    except Exception:
        raise


def wait(check, label, timeout=90):
    deadline = time.monotonic() + timeout
    error = None
    while time.monotonic() < deadline:
        try:
            value = check()
            if value:
                return value
        except (OSError, ValueError, KeyError) as exc:
            error = exc
        time.sleep(0.5)
    raise RuntimeError(f"timeout waiting for {label}: {error}")


def rpc(port, method):
    with urllib.request.urlopen(f"http://127.0.0.1:{port}/{method}", timeout=10) as response:
        data = response.read(1_048_577)
    if len(data) > 1_048_576:
        raise ValueError("oversized CometBFT response")
    value = json.loads(data)
    if value.get("error"):
        raise ValueError(value["error"])
    return value["result"]


def proof_available(port, path, key, state_height):
    result = rpc(port, "abci_query?" + urllib.parse.urlencode({
        "path": f'"{path}"',
        "data": "0x" + key,
        "height": state_height,
        "prove": "true",
    }))
    response = result.get("response", {})
    return int(response.get("code", 1)) == 0 and bool(response.get("value"))


def height(port=26701):
    return int(rpc(port, "status")["sync_info"]["latest_block_height"])


def broadcast(transaction, port=26701):
    result = rpc(port, "broadcast_tx_commit?" + urllib.parse.urlencode({"tx": "0x" + transaction}))
    if int(result["check_tx"]["code"]) or int(result["tx_result"]["code"]):
        raise RuntimeError(f"consensus rejected governance transaction: {result}")
    return int(result["height"])


def configure(path, changes):
    section = ""
    lines = []
    found = set()
    for line in path.read_text().splitlines():
        match = re.fullmatch(r"\[([^]]+)\]", line)
        if match:
            section = match[1]
        assignment = re.match(r"([a-z_]+)\s*=", line)
        key = (section, assignment[1]) if assignment else None
        if key in changes:
            line = f"{key[1]} = {json.dumps(changes[key])}"
            found.add(key)
        lines.append(line)
    missing = set(changes) - found
    if missing:
        raise RuntimeError(f"CometBFT configuration fields not found: {missing}")
    path.write_text("\n".join(lines) + "\n")


def check_port(port):
    with socket.socket() as probe:
        probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        probe.bind(("0.0.0.0", port))


def init_identity(home, config):
    home.mkdir(mode=0o700)
    runtime = home / "run"
    runtime.mkdir(mode=0o700)
    environment = dict(os.environ, HOME=str(home), XDG_RUNTIME_DIR=str(runtime))
    run([CLI, "--config", config, "init", "--user"], env=environment)
    identity = json_command([CLI, "--config", config, "identity", "show", "--json"], env=environment)
    return identity, home / ".local/share/dainet"


def host_command(argv, *, capture=True):
    return run(
        [
            "docker", "run", "--rm", "--pull=never", "--privileged", "--pid=host",
            "debian:bookworm-slim", "nsenter", "-t", "1", "-m", "-u", "-i", "-n", "-p", "--",
            *argv,
        ],
        capture=capture,
    )


def local_identity():
    return json.loads(host_command([
        "/usr/sbin/runuser", "-u", "dainet", "--", "/usr/bin/dainet",
        "--config", "/etc/dainet/config.toml", "identity", "show", "--json",
    ]))


def toml_array(values):
    return "[" + ", ".join(json.dumps(value) for value in values) + "]"


def config_text(profile, fingerprint, registry, data_dir, cache_dir, socket_path, port, rpc_port=None):
    lines = [
        "schema_version = 1",
        'mode = "production"',
        "production_enabled = true",
        "sharing = false",
        "storage_quota = 1073741824",
        f"data_dir = {json.dumps(data_dir)}",
        f"cache_dir = {json.dumps(cache_dir)}",
        f"socket_path = {json.dumps(socket_path)}",
        f"trusted_profile_fingerprint = {json.dumps(fingerprint)}",
    ]
    if rpc_port:
        lines.append(f'consensus_rpc = "127.0.0.1:{rpc_port}"')
    lines.extend([
        "",
        "[network]",
        'mode = "production"',
        "serve_storage = false",
        "serve_compute = false",
        f'listen = ["/ip4/0.0.0.0/tcp/{port}"]',
        f"bootstrap = {toml_array(profile['bootstrap'])}",
        "allowlist = []",
        "",
        "[network_profile]",
        f"schema_version = {profile['schema_version']}",
        f"kind = {json.dumps(profile['kind'])}",
        f"network_id = {json.dumps(profile['network_id'])}",
        f"genesis_hash = {json.dumps(profile['genesis_hash'])}",
        f"chain_id = {json.dumps(profile['chain_id'])}",
        f"checkpoint_height = {profile['checkpoint_height']}",
        f"trusted_checkpoint = {json.dumps(profile['trusted_checkpoint'])}",
        f"trust_period_seconds = {profile['trust_period_seconds']}",
        f"maximum_header_age_seconds = {profile['maximum_header_age_seconds']}",
        f"reservation_genesis = {json.dumps(profile['reservation_genesis'])}",
        f"work_policy = {json.dumps(profile['work_policy'])}",
        f"protocol = {json.dumps(profile['protocol'])}",
        f"bootstrap = {toml_array(profile['bootstrap'])}",
        f"relays = {toml_array(profile['relays'])}",
        "finality_sources = []",
        f"finality_peers = {toml_array(profile['finality_peers'])}",
        f"registry_policy = {json.dumps(profile['registry_policy'])}",
        "",
        "[registry]",
        f"network = {json.dumps(registry['network'])}",
        f"proposers = {toml_array(registry['proposers'])}",
        f"validators = {toml_array(registry['validators'])}",
        f"quorum = {registry['quorum']}",
        f"allow_validation = {str(registry['allow_validation']).lower()}",
        "",
    ])
    return "\n".join(lines)


def generate_signing_key(state, fingerprint_file):
    home = state / "profile-signing-gnupg"
    home.mkdir(mode=0o700)
    environment = dict(os.environ, GNUPGHOME=str(home))
    identity = f"DAInet Founder Profile {int(time.time())} <founder-profile@dainet.invalid>"
    run(["gpg", "--batch", "--passphrase", "", "--quick-generate-key", identity, "ed25519", "sign", "1y"], env=environment)
    listing = run(["gpg", "--batch", "--with-colons", "--fingerprint", identity], env=environment)
    fingerprint = next(line.split(":")[9] for line in listing.splitlines() if line.startswith("fpr:"))
    run([
        "gpg", "--batch", "--local-user", fingerprint, "--armor", "--detach-sign",
        "--output", str(fingerprint_file) + ".asc", fingerprint_file,
    ], env=environment)
    public = run(["gpg", "--batch", "--armor", "--export", fingerprint], env=environment)
    write_new(state / "network/profile-signing-public.asc", public + "\n", 0o644)
    return fingerprint


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--state-dir", type=Path, default=ROOT / ".dainet-founder")
    parser.add_argument("--advertise-ip", required=True, help="public IPv4 placed in the signed profile")
    parser.add_argument("--lan-ip", required=True, help="LAN IPv4 used by co-located nodes")
    parser.add_argument(
        "--network-id",
        default="dainet-founder-production-v1",
        help="lowercase network label bound into the signed profile",
    )
    parser.add_argument("--model-root", help="optional exact 32-byte governed model commitment")
    parser.add_argument("--runtime-root", help="optional exact 32-byte governed runtime commitment")
    parser.add_argument("--suite-root", help="optional exact 32-byte governed suite commitment")
    parser.add_argument(
        "--external-bootstrap",
        action="append",
        default=[],
        metavar="MULTIADDR",
        help="pre-enrolled public bootstrap/relay address (repeatable, maximum four)",
    )
    parser.add_argument(
        "--allocation",
        action="append",
        default=[],
        metavar="ED25519_NODE_ID=UNITS",
        help="additional finite genesis allocation (repeatable)",
    )
    parser.add_argument(
        "--local-data-dir",
        default="/var/lib/dainet",
        help="installed-node state directory (must be /var/lib/dainet or one direct child)",
    )
    parser.add_argument("--switch-local", action="store_true", help="back up and switch the installed host node to this profile")
    args = parser.parse_args()
    public_ip = str(ipaddress.IPv4Address(args.advertise_ip))
    lan_ip = str(ipaddress.IPv4Address(args.lan_ip))
    if not re.fullmatch(r"[a-z0-9_-]{1,64}", args.network_id):
        raise SystemExit("invalid network id")
    governed_roots = [args.model_root, args.runtime_root, args.suite_root]
    if any(governed_roots) and not all(governed_roots):
        raise SystemExit("model, runtime and suite roots must be supplied together")
    if any(root is not None and not re.fullmatch(r"[0-9a-f]{64}", root) for root in governed_roots):
        raise SystemExit("governed roots must be lowercase 32-byte hex commitments")
    external_bootstraps = list(dict.fromkeys(args.external_bootstrap))
    if len(external_bootstraps) != len(args.external_bootstrap) or len(external_bootstraps) > 4:
        raise SystemExit("external bootstrap addresses must be unique and at most four")
    for address in external_bootstraps:
        match = re.fullmatch(r"/ip4/([^/]+)/tcp/([0-9]+)/p2p/([1-9A-HJ-NP-Za-km-z]+)", address)
        if not match:
            raise SystemExit(f"invalid external bootstrap multiaddress: {address}")
        ipaddress.IPv4Address(match.group(1))
        if not 1 <= int(match.group(2)) <= 65535:
            raise SystemExit(f"invalid external bootstrap port: {address}")
    extra_allocations = {}
    for value in args.allocation:
        account, separator, amount_text = value.partition("=")
        if (
            separator != "="
            or not re.fullmatch(r"ed25519:[0-9a-f]{64}", account)
            or not amount_text.isascii()
            or not amount_text.isdigit()
        ):
            raise SystemExit(f"invalid additional allocation: {value}")
        amount = int(amount_text)
        if account in extra_allocations or not 1 <= amount <= 2**63 - 1:
            raise SystemExit(f"duplicate or out-of-range additional allocation: {value}")
        extra_allocations[account] = amount
    local_data_dir = Path(args.local_data_dir)
    if not local_data_dir.is_absolute() or (
        local_data_dir != Path("/var/lib/dainet")
        and local_data_dir.parent != Path("/var/lib/dainet")
    ):
        raise SystemExit("local data directory must be /var/lib/dainet or one direct child")
    state = args.state_dir.resolve()
    if state.exists():
        raise SystemExit(f"refusing existing founder state: {state}")
    longest_socket = state / "adjudicator-4/run/dainet.sock"
    if len(os.fsencode(longest_socket)) > 100:
        raise SystemExit(f"founder state path is too long for Unix sockets: {state}")
    for binary in [ENGINE, CLI, BOOTSTRAP, PROFILE, TARGET / "dainetd", TARGET / "dainet-consensus-adapter"]:
        if not binary.is_file():
            raise SystemExit(f"missing required built binary: {binary}")
    for port in PORTS:
        check_port(port)
    state.mkdir(mode=0o700)
    network_dir = state / "network"
    network_dir.mkdir(mode=0o700)
    local = local_identity()
    validators = []
    for number in range(1, 5):
        node = state / f"node-{number}"
        node.mkdir(mode=0o700)
        comet = node / "comet"
        run([ENGINE, "init", "--home", comet])
        key = json.loads((comet / "config/priv_validator_key.json").read_text())
        seed = base64.b64decode(key["priv_key"]["value"])[:32]
        governance_key = node / "governance.key"
        descriptor = os.open(governance_key, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(descriptor, "wb") as output:
            output.write(seed)
            output.flush()
            os.fsync(output.fileno())
        identity, data = init_identity(node / "home", node / "initial-private.toml")
        validators.append({
            "number": number,
            "node": node,
            "comet": comet,
            "governance_key": governance_key,
            "comet_key": key["pub_key"],
            "comet_node_id": run([ENGINE, "show-node-id", "--home", comet]),
            "identity": identity,
            "data": data,
        })
    adjudicators = []
    for number in range(1, 5):
        identity, data = init_identity(state / f"adjudicator-{number}", state / f"adjudicator-{number}.toml")
        adjudicators.append({"identity": identity, "key": data / "identity.key"})

    registry = {
        "network": args.network_id,
        "proposers": [local["node_id"]],
        "validators": sorted(item["identity"]["node_id"] for item in validators),
        "quorum": 3,
        "allow_validation": False,
    }
    commitments = {name: secrets.token_hex(32) for name in ["network", "policy", "model", "runtime", "suite"]}
    if all(governed_roots):
        commitments.update({
            "model": args.model_root,
            "runtime": args.runtime_root,
            "suite": args.suite_root,
        })
    allocations = {
        account: 1000000
        for account in {
            local["node_id"],
            *(item["identity"]["node_id"] for item in validators),
            *(item["identity"]["node_id"] for item in adjudicators),
        }
    }
    for account, amount in extra_allocations.items():
        if account in allocations:
            raise SystemExit(f"additional allocation duplicates a founder role: {account}")
        allocations[account] = amount
    specification = {
        "schema_version": 1,
        "network_seed": commitments["network"],
        "governance": {
            "review_blocks": 3,
            "voting_blocks": 12,
            "activation_delay_blocks": 3,
            "min_members": 4,
            "max_members": 16,
            "members": [
                {
                    "operator": hashlib.sha256(f"founder-validator-{item['number']}".encode()).hexdigest(),
                    "key": "ed25519:" + base64.b64decode(item["comet_key"]["value"]).hex(),
                }
                for item in validators
            ],
        },
        "assignment": {
            "policy": commitments["policy"],
            "epoch": 1,
            "model": commitments["model"],
            "runtime": commitments["runtime"],
            "suite": commitments["suite"],
            "reviewers": [item["identity"]["node_id"] for item in validators],
            "adjudicators": [item["identity"]["node_id"] for item in adjudicators],
            "challenge_blocks": 20,
            "maximum_lifetime_blocks": 10000,
        },
        "allocations": [
            {"account": account, "amount": amount}
            for account, amount in sorted(allocations.items())
        ],
        "registry": registry,
    }
    spec_path = network_dir / "genesis-specification.json"
    write_new(spec_path, json.dumps(specification, indent=2) + "\n")
    genesis_path = network_dir / "application-genesis.pb"
    summary = json.loads(run([BOOTSTRAP, "generate", spec_path, genesis_path]))
    write_new(network_dir / "application-genesis.json", json.dumps(summary, indent=2) + "\n", 0o644)

    comet_genesis = json.loads((validators[0]["comet"] / "config/genesis.json").read_text())
    comet_genesis["chain_id"] = summary["chain_id"]
    comet_genesis["initial_height"] = "1"
    comet_genesis["validators"] = [
        {
            "address": hashlib.sha256(base64.b64decode(item["comet_key"]["value"])).hexdigest()[:40].upper(),
            "pub_key": item["comet_key"],
            "power": "1",
            "name": f"founder-validator-{item['number']}",
        }
        for item in validators
    ]
    comet_genesis["app_state"] = {"reference_genesis": genesis_path.read_bytes().hex()}
    comet_genesis["consensus_params"]["block"]["max_bytes"] = "524288"
    comet_genesis["consensus_params"]["evidence"]["max_bytes"] = "65536"
    comet_genesis["consensus_params"]["evidence"]["max_age_num_blocks"] = "1000"
    for item in validators:
        number = item["number"]
        (item["comet"] / "config/genesis.json").write_text(json.dumps(comet_genesis, separators=(",", ":")) + "\n")
        peers = ",".join(
            f"{other['comet_node_id']}@127.0.0.1:{26660 + other['number']}"
            for other in validators if other["number"] != number
        )
        configure(item["comet"] / "config/config.toml", {
            ("", "proxy_app"): f"unix:///state/node-{number}/abci.sock",
            ("", "log_level"): "info",
            ("rpc", "laddr"): f"tcp://127.0.0.1:{26700 + number}",
            ("p2p", "laddr"): f"tcp://0.0.0.0:{26660 + number}",
            ("p2p", "persistent_peers"): peers,
            ("p2p", "persistent_peers_max_dial_period"): "5s",
            ("p2p", "addr_book_strict"): False,
            ("p2p", "allow_duplicate_ip"): True,
            ("p2p", "pex"): True,
            ("mempool", "size"): 256,
            ("mempool", "max_txs_bytes"): 2_097_152,
            ("mempool", "max_tx_bytes"): 16_400,
            ("consensus", "timeout_commit"): "2s",
            ("consensus", "timeout_propose"): "3s",
            ("consensus", "timeout_prevote"): "1s",
            ("consensus", "timeout_precommit"): "1s",
        })

    compose_env = dict(os.environ, FOUNDER_STATE=str(state), FOUNDER_UID=str(os.getuid()), FOUNDER_GID=str(os.getgid()))
    write_new(state / "compose.env", f"FOUNDER_STATE={state}\nFOUNDER_UID={os.getuid()}\nFOUNDER_GID={os.getgid()}\n", 0o600)
    run([
        "docker", "build", "--pull=false", "--network=none", "-t", "dainet-founder-node:local",
        "-f", ROOT / "deploy/founder-network/Dockerfile", ROOT,
    ], capture=False, timeout=600)
    run([
        "docker", "compose", "-f", COMPOSE, "up", "--pull", "never", "--no-build", "-d",
    ], env=compose_env, capture=False, timeout=180)
    wait(lambda: min(height(26700 + number) for number in range(1, 5)) >= 4, "four-validator consensus", 120)

    proposal = json.loads(run([BOOTSTRAP, "propose", genesis_path, validators[0]["node"] / "application.sqlite3", validators[0]["governance_key"]]))
    broadcast(proposal["tx"])
    def voting_open():
        status = json.loads(run([BOOTSTRAP, "status", genesis_path, validators[0]["node"] / "application.sqlite3"]))
        return status["pending"] and status["height"] >= status["pending"][0]["vote_start"]
    wait(voting_open, "governance voting window", 60)
    for item in validators[:3]:
        vote = json.loads(run([BOOTSTRAP, "vote", genesis_path, item["node"] / "application.sqlite3", item["governance_key"], proposal["proposal"]]))
        broadcast(vote["tx"])
    wait(
        lambda: json.loads(run([BOOTSTRAP, "status", genesis_path, validators[0]["node"] / "application.sqlite3"]))["work_policy_enabled"],
        "work-policy activation", 180,
    )
    def checkpoint_ready():
        current = height()
        if current < 12:
            return False
        required = [
            ("/dainet/reference/policy/v1", summary["work_policy"]),
            ("/dainet/reference/assignment/v1", summary["work_policy"]),
            *(
                ("/dainet/reference/account/v1", allocation["account"].removeprefix("ed25519:"))
                for allocation in specification["allocations"]
            ),
        ]
        return current if all(
            proof_available(26701, path, key, current) for path, key in required
        ) else False

    checkpoint_height = wait(checkpoint_ready, "post-activation proof checkpoint", 90)
    commit = rpc(26701, f"commit?height={checkpoint_height}")
    checkpoint = commit["signed_header"]["commit"]["block_id"]["hash"].lower()

    peers = [item["identity"]["peer_id"] for item in validators]
    public_addresses = [f"/ip4/{public_ip}/tcp/{30400 + number}/p2p/{peers[number - 1]}" for number in range(1, 5)]
    lan_addresses = [f"/ip4/{lan_ip}/tcp/{30400 + number}/p2p/{peers[number - 1]}" for number in range(1, 5)]
    bootstrap = public_addresses[: 4 - len(external_bootstraps)] + lan_addresses + external_bootstraps
    relays = (external_bootstraps + public_addresses)[:2]
    profile_input = {
        "schema_version": 2,
        "kind": "production",
        "network_id": registry["network"],
        "genesis_hash": summary["genesis_hash"],
        "chain_id": summary["chain_id"],
        "checkpoint_height": checkpoint_height,
        "trusted_checkpoint": checkpoint,
        "trust_period_seconds": 86400,
        "maximum_header_age_seconds": 15,
        "reservation_genesis": summary["reservation_genesis"],
        "work_policy": summary["work_policy"],
        "protocol": "/dainet/identify/6",
        "bootstrap": bootstrap,
        "relays": relays,
        "finality_sources": [],
        "finality_peers": [item["identity"]["node_id"] for item in validators],
        "registry_policy": summary["registry_policy"],
    }
    profile_input_path = network_dir / "network-profile-input.json"
    write_new(profile_input_path, json.dumps(profile_input, indent=2) + "\n", 0o644)
    fingerprint = run([PROFILE, profile_input_path, network_dir])
    canonical_profile = json.loads((network_dir / "network-profile.json").read_text())
    signing_fingerprint = generate_signing_key(state, network_dir / "network-profile.fingerprint")

    for item in validators:
        number = item["number"]
        text = config_text(
            canonical_profile, fingerprint, registry,
            f"/state/node-{number}/home/.local/share/dainet",
            f"/state/node-{number}/cache", f"/state/node-{number}/run/control.sock",
            30400 + number, 26700 + number,
        )
        write_new(item["node"] / "dainet.toml", text, 0o600)
        (item["node"] / "cache").mkdir(mode=0o700)
        (item["node"] / "run").mkdir(mode=0o700)
        run([CLI, "--config", item["node"] / "dainet.toml", "config", "validate"])
    run(["docker", "compose", "-f", COMPOSE, "up", "-d", "--force-recreate"], env=compose_env, capture=False, timeout=180)

    local_config = state / "local-host-production.toml"
    write_new(local_config, config_text(
        canonical_profile, fingerprint, registry,
        str(local_data_dir), "/var/cache/dainet/models", "/run/dainet/control.sock", 30333,
    ), 0o600)
    run([CLI, "--config", local_config, "config", "validate"])
    backup = {
        "config": host_command(["/bin/cat", "/etc/dainet/config.toml"]),
        "config_sha256": host_command(["/usr/bin/sha256sum", "/etc/dainet/config.toml"]).split()[0],
        "identity_sha256": host_command(["/usr/bin/sha256sum", "/var/lib/dainet/identity.key"]).split()[0],
        "identity": local,
    }
    write_new(state / "local-host-backup.json", json.dumps(backup, indent=2) + "\n")
    if args.switch_local:
        if local_data_dir != Path("/var/lib/dainet"):
            host_command([
                "/usr/bin/install", "-d", "-o", "dainet", "-g", "dainet", "-m", "0700",
                str(local_data_dir),
            ], capture=False)
            host_command([
                "/usr/bin/install", "-o", "dainet", "-g", "dainet", "-m", "0600",
                "/var/lib/dainet/identity.key", str(local_data_dir / "identity.key"),
            ], capture=False)
        host_command(["/usr/bin/install", "-o", "root", "-g", "root", "-m", "0644", str(local_config), "/etc/dainet/config.toml"], capture=False)
        host_command(["/usr/bin/systemctl", "restart", "dainet.service"], capture=False)

    report = {
        "status": "founder-operated-production-candidate",
        "created_unix": int(time.time()),
        "source_commit": run(["git", "rev-parse", "HEAD"]),
        "source_dirty": bool(run(["git", "status", "--porcelain"])),
        "profile_fingerprint": fingerprint,
        "profile_signing_fingerprint": signing_fingerprint,
        "genesis_sha256": hashlib.sha256(genesis_path.read_bytes()).hexdigest(),
        "genesis": summary,
        "checkpoint_height": checkpoint_height,
        "trusted_checkpoint": checkpoint,
        "local_node": local,
        "local_switched": args.switch_local,
        "bootstrap": bootstrap,
        "relays": relays,
        "finality_peers": [item["identity"]["node_id"] for item in validators],
        "validators": [
            {
                "name": f"founder-validator-{item['number']}",
                "comet_node_id": item["comet_node_id"],
                "comet_p2p": f"{public_ip}:{26660 + item['number']}",
                **item["identity"],
            }
            for item in validators
        ],
        "registry": registry,
        "limitations": [
            "all four validator/bootstrap/finality identities are controlled by one operator and one host",
            "public address reachability requires external firewall/NAT/VPN forwarding and has not been independently verified",
            "the profile signing key is local founder custody, not production separation-of-duties custody",
            "independent security review, observation period, independent operators, and P14-P18 acceptance remain pending",
        ],
    }
    write_new(state / "deployment-report.json", json.dumps(report, indent=2) + "\n", 0o644)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
