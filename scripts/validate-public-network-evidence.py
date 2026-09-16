#!/usr/bin/env python3
"""Fail-closed validator for P14/P15 public-network evidence manifests.

This checks manifest shape and minimum acceptance counts only. It does not decide
whether operators are genuinely independent; that requires human/independent review.
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import pathlib
import sys

MAX_BYTES = 1024 * 1024


def fail(message: str) -> None:
    raise SystemExit(message)


def read_json(path: pathlib.Path) -> dict:
    raw = path.read_bytes()
    if not raw or len(raw) > MAX_BYTES:
        fail("evidence manifest must be non-empty and <= 1 MiB")
    value = json.loads(raw)
    if not isinstance(value, dict):
        fail("evidence manifest must be a JSON object")
    return value


def text(value: object, label: str, maximum: int = 256) -> str:
    if not isinstance(value, str) or not value or len(value) > maximum:
        fail(f"invalid {label}")
    return value


def parse_time(value: object, label: str) -> dt.datetime:
    item = text(value, label, 64)
    try:
        parsed = dt.datetime.fromisoformat(item.replace("Z", "+00:00"))
    except ValueError as exc:
        fail(f"invalid {label}: {exc}")
    if parsed.tzinfo is None:
        fail(f"{label} must include timezone")
    return parsed.astimezone(dt.timezone.utc)


def validate_hash(value: object, label: str) -> str:
    item = text(value, label, 64)
    if len(item) != 64 or any(c not in "0123456789abcdef" for c in item):
        fail(f"invalid {label}")
    return item


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("manifest", type=pathlib.Path)
    parser.add_argument("--gate", choices=("p14", "p15"), required=True)
    args = parser.parse_args()
    manifest = read_json(args.manifest)
    if manifest.get("schema_version") != 1:
        fail("unsupported evidence schema")
    validate_hash(manifest.get("profile_fingerprint"), "profile_fingerprint")
    validate_hash(manifest.get("release_sha256"), "release_sha256")
    started = parse_time(manifest.get("started_at"), "started_at")
    ended = parse_time(manifest.get("ended_at"), "ended_at")
    if ended <= started:
        fail("ended_at must be after started_at")

    hosts = manifest.get("hosts")
    if not isinstance(hosts, list) or not hosts or len(hosts) > 256:
        fail("hosts must contain 1..256 entries")
    host_ids: set[str] = set()
    operators: set[str] = set()
    regions: set[str] = set()
    residential = 0
    for index, host in enumerate(hosts):
        if not isinstance(host, dict):
            fail(f"host {index} must be an object")
        host_id = text(host.get("host_id"), f"hosts[{index}].host_id", 128)
        operator = text(host.get("operator_id"), f"hosts[{index}].operator_id", 128)
        region = text(host.get("region"), f"hosts[{index}].region", 128)
        network = text(host.get("network_type"), f"hosts[{index}].network_type", 32)
        if network not in {"residential", "vps", "datacenter", "other"}:
            fail(f"invalid hosts[{index}].network_type")
        if host_id in host_ids:
            fail("duplicate host_id")
        host_ids.add(host_id)
        operators.add(operator)
        regions.add(region)
        residential += int(network == "residential")

    scenarios = manifest.get("scenarios")
    if not isinstance(scenarios, list) or len(scenarios) > 512:
        fail("scenarios must be a bounded array")
    required = {
        "direct",
        "relay",
        "restart_recovery",
        "bootstrap_loss_recovery",
        "relay_loss_recovery",
        "partition_recovery",
    }
    passed: set[str] = set()
    for index, scenario in enumerate(scenarios):
        if not isinstance(scenario, dict):
            fail(f"scenario {index} must be an object")
        name = text(scenario.get("name"), f"scenarios[{index}].name", 128)
        if scenario.get("passed") is True:
            passed.add(name)
    missing = sorted(required - passed)
    if missing:
        fail("missing passed scenarios: " + ", ".join(missing))

    if args.gate == "p14":
        if len(host_ids) < 3 or len(operators) < 3 or residential < 1:
            fail("P14 requires >=3 hosts, >=3 declared operators and residential evidence")
    else:
        duration = ended - started
        if len(host_ids) < 20:
            fail("P15 requires >=20 hosts")
        if len(operators) < 20:
            fail("P15 manifest requires >=20 declared independent operators")
        if len(regions) < 3:
            fail("P15 requires >=3 regions")
        if duration < dt.timedelta(days=30):
            fail("P15 requires >=30 consecutive days")
        if manifest.get("material_safety_failure") is not False:
            fail("P15 window cannot contain a material safety failure")

    digest = hashlib.sha256(args.manifest.read_bytes()).hexdigest()
    result = {
        "gate": args.gate.upper(),
        "manifest_sha256": digest,
        "hosts": len(host_ids),
        "declared_operators": len(operators),
        "regions": len(regions),
        "residential_hosts": residential,
        "duration_seconds": int((ended - started).total_seconds()),
        "shape_valid": True,
        "independence_requires_external_review": True,
    }
    json.dump(result, sys.stdout, sort_keys=True)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
