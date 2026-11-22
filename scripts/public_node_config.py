"""Render a non-contributing DAInet node configuration for a pinned network."""
import json


def toml_array(values):
    return "[" + ", ".join(json.dumps(value) for value in values) + "]"


def config_text(profile, fingerprint, registry, data_dir, cache_dir, socket_path, port, rpc_port=None, *, ipv6=False):
    mode = {"production": "production", "invited-testnet": "public-testnet",
            "permissionless-testnet": "permissionless-testnet"}[profile["kind"]]
    listener = "/ip6/::" if ipv6 else "/ip4/0.0.0.0"
    lines = [
        "schema_version = 1",
        f"mode = {json.dumps(mode)}",
        f"production_enabled = {str(mode == 'production').lower()}",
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
        f"mode = {json.dumps(mode)}",
        "serve_storage = false",
        "serve_compute = false",
        f'listen = ["{listener}/tcp/{port}", "{listener}/udp/{port}/quic-v1"]',
        f"bootstrap = {toml_array(profile['bootstrap'])}",
        f"allowlist = {toml_array(profile.get('invited_nodes', []))}",
        "",
        "[network_profile]",
        f"schema_version = {profile['schema_version']}",
        f"kind = {json.dumps(profile['kind'])}",
        *([f"invited_nodes = {toml_array(profile['invited_nodes'])}"] if profile.get("invited_nodes") else []),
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
        "allow_validation = false",
        "",
    ])
    return "\n".join(lines)
