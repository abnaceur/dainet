#!/usr/bin/env python3
"""Validate sanitized P14/P15 campaign evidence structure.

This tool checks evidence completeness and minimum numeric/date requirements only.
It cannot prove operator independence, network geography, security, or production
acceptance. Those remain external review decisions under the production contract.
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import pathlib
import re
import sys
from typing import Any

HEX64 = re.compile(r"^[0-9a-f]{64}$")
FORBIDDEN_KEYS = {
    "private_key",
    "secret",
    "password",
    "token",
    "mnemonic",
    "seed",
    "residential_address",
    "exact_address",
}


def load(path: pathlib.Path) -> Any:
    data = path.read_bytes()
    if not data or len(data) > 1_048_576:
        raise ValueError(f"invalid evidence size: {path}")
    return json.loads(data)


def scan_forbidden(value: Any, where: str = "$") -> None:
    if isinstance(value, dict):
        for key, child in value.items():
            lowered = key.lower()
            if lowered in FORBIDDEN_KEYS or lowered.endswith("_private_key"):
                raise ValueError(f"forbidden sensitive field {where}.{key}")
            scan_forbidden(child, f"{where}.{key}")
    elif isinstance(value, list):
        for index, child in enumerate(value):
            scan_forbidden(child, f"{where}[{index}]")


def require_hex64(value: Any, label: str) -> str:
    if not isinstance(value, str) or not HEX64.fullmatch(value):
        raise ValueError(f"{label} must be lowercase 32-byte hex")
    return value


def parse_date(value: Any, label: str) -> dt.date:
    if not isinstance(value, str):
        raise ValueError(f"{label} date missing")
    try:
        return dt.date.fromisoformat(value)
    except ValueError as exc:
        raise ValueError(f"invalid {label} date") from exc


def campaign_digest(root: pathlib.Path) -> str:
    digest = hashlib.sha256()
    for path in sorted(p for p in root.rglob("*.json") if p.is_file()):
        rel = path.relative_to(root).as_posix().encode()
        data = path.read_bytes()
        digest.update(len(rel).to_bytes(4, "big"))
        digest.update(rel)
        digest.update(len(data).to_bytes(8, "big"))
        digest.update(data)
    return digest.hexdigest()


def validate(root: pathlib.Path) -> dict[str, Any]:
    campaign_path = root / "campaign.json"
    if not campaign_path.is_file():
        raise ValueError("campaign.json missing")
    campaign = load(campaign_path)
    scan_forbidden(campaign)
    if campaign.get("schema_version") != 1:
        raise ValueError("campaign schema_version must equal 1")
    mode = campaign.get("mode")
    if mode not in {"invited-testnet", "permissionless-testnet"}:
        raise ValueError("unsupported campaign mode")
    release_hash = require_hex64(campaign.get("release_sha256"), "release_sha256")
    profile_hash = require_hex64(campaign.get("profile_fingerprint"), "profile_fingerprint")
    application_genesis = require_hex64(campaign.get("application_genesis"), "application_genesis")
    source_commit = campaign.get("source_commit")
    if not isinstance(source_commit, str) or not re.fullmatch(r"[0-9a-f]{40}", source_commit):
        raise ValueError("source_commit must be a full lowercase commit SHA")
    start = parse_date(campaign.get("observation_start"), "observation_start")
    end = parse_date(campaign.get("observation_end"), "observation_end")
    if end < start:
        raise ValueError("observation_end precedes observation_start")

    operator_dir = root / "operators"
    enrollments: list[dict[str, Any]] = []
    if operator_dir.is_dir():
        for entry in sorted(operator_dir.iterdir()):
            path = entry / "enrollment.json"
            if not path.is_file():
                continue
            enrollment = load(path)
            scan_forbidden(enrollment)
            if enrollment.get("schema_version") != 1:
                raise ValueError(f"bad enrollment schema: {entry.name}")
            if enrollment.get("evidence_id") != entry.name:
                raise ValueError(f"operator directory/evidence_id mismatch: {entry.name}")
            if enrollment.get("independence_attested") is not True:
                raise ValueError(f"operator independence not attested: {entry.name}")
            ref = enrollment.get("independence_attestation_ref")
            if not isinstance(ref, str) or not (1 <= len(ref) <= 256):
                raise ValueError(f"operator independence attestation ref missing: {entry.name}")
            if enrollment.get("access_class") not in {"residential-nat", "residential-cgnat", "public-vps"}:
                raise ValueError(f"invalid access_class: {entry.name}")
            region = enrollment.get("region")
            if not isinstance(region, str) or not (2 <= len(region) <= 64):
                raise ValueError(f"invalid region: {entry.name}")
            node_id = enrollment.get("node_id")
            peer_id = enrollment.get("peer_id")
            if not isinstance(node_id, str) or not node_id or len(node_id) > 128:
                raise ValueError(f"invalid node_id: {entry.name}")
            if not isinstance(peer_id, str) or not peer_id or len(peer_id) > 128:
                raise ValueError(f"invalid peer_id: {entry.name}")
            if enrollment.get("release_sha256") != release_hash:
                raise ValueError(f"operator package differs from campaign: {entry.name}")
            if enrollment.get("profile_fingerprint") != profile_hash:
                raise ValueError(f"operator profile differs from campaign: {entry.name}")
            if enrollment.get("application_genesis") != application_genesis:
                raise ValueError(f"operator genesis differs from campaign: {entry.name}")
            enrollments.append(enrollment)

    dates = [start + dt.timedelta(days=i) for i in range((end - start).days + 1)]
    daily_records = 0
    missing_daily: list[str] = []
    for enrollment in enrollments:
        base = operator_dir / enrollment["evidence_id"] / "daily"
        for day in dates:
            path = base / f"{day.isoformat()}.json"
            if not path.is_file():
                missing_daily.append(f"{enrollment['evidence_id']}:{day.isoformat()}")
                continue
            record = load(path)
            scan_forbidden(record)
            if record.get("schema_version") != 1 or record.get("date") != day.isoformat():
                raise ValueError(f"invalid daily record: {path}")
            if record.get("release_sha256") != release_hash:
                raise ValueError(f"daily package hash changed: {path}")
            if record.get("profile_fingerprint") != profile_hash:
                raise ValueError(f"daily profile changed: {path}")
            if record.get("application_genesis") != application_genesis:
                raise ValueError(f"daily genesis changed: {path}")
            if record.get("material_safety_failure") is True:
                raise ValueError(f"material safety failure recorded: {path}; restart observation window")
            daily_records += 1

    regions = {item["region"] for item in enrollments}
    days = len(dates)
    p15_numeric_minimums = (
        mode == "permissionless-testnet"
        and len(enrollments) >= 20
        and len(regions) >= 3
        and days >= 30
        and not missing_daily
    )
    return {
        "schema_version": 1,
        "mode": mode,
        "operators": len(enrollments),
        "regions": len(regions),
        "observation_days": days,
        "daily_records": daily_records,
        "missing_daily_records": len(missing_daily),
        "p15_numeric_minimums_present": p15_numeric_minimums,
        "external_independence_review_required": True,
        "external_security_review_required": True,
        "production_acceptance": False,
        "campaign_digest_sha256": campaign_digest(root),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("campaign", type=pathlib.Path)
    args = parser.parse_args()
    try:
        result = validate(args.campaign.resolve())
    except (OSError, ValueError, json.JSONDecodeError) as exc:
        print(json.dumps({"valid": False, "error": str(exc)}, sort_keys=True))
        return 1
    print(json.dumps({"valid": True, **result}, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
