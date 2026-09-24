#!/usr/bin/env python3
"""Verify and reapply the founder network's immutable signed profile."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
loader = importlib.util.spec_from_file_location("founder_provision", ROOT / "scripts/provision-founder-network.py")
provision = importlib.util.module_from_spec(loader)
loader.loader.exec_module(provision)


def atomic(path, text, mode=0o600):
    descriptor, temporary = tempfile.mkstemp(prefix=".dainet-apply-", dir=path.parent)
    try:
        os.fchmod(descriptor, mode)
        with os.fdopen(descriptor, "w") as output:
            descriptor = -1
            output.write(text)
            output.flush()
            os.fsync(output.fileno())
        os.replace(temporary, path)
        directory = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
        try:
            os.fsync(directory)
        finally:
            os.close(directory)
    finally:
        if descriptor >= 0:
            os.close(descriptor)
        if os.path.exists(temporary):
            os.unlink(temporary)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile_directory", type=Path)
    parser.add_argument("--state-dir", type=Path, default=ROOT / ".dainet-founder")
    args = parser.parse_args()
    state = args.state_dir.resolve()
    profile_dir = args.profile_directory.resolve()
    if profile_dir != state / "network" and profile_dir.parent != state / "network":
        raise SystemExit("profile directory must be the founder network directory or one direct child")
    for name in ["network-profile.json", "network-profile.fingerprint", "network-profile.fingerprint.asc"]:
        path = profile_dir / name
        if not path.is_file() or path.is_symlink():
            raise SystemExit(f"missing regular signed profile input: {path}")
    report_path = state / "deployment-report.json"
    report = json.loads(report_path.read_text())
    signer = report["profile_signing_fingerprint"]
    environment = dict(os.environ, GNUPGHOME=str(state / "profile-signing-gnupg"))
    signature_status = provision.run([
        "gpg", "--batch", "--status-fd", "1", "--verify",
        profile_dir / "network-profile.fingerprint.asc", profile_dir / "network-profile.fingerprint",
    ], env=environment)
    valid = [line.split() for line in signature_status.splitlines() if " VALIDSIG " in line]
    if not valid or signer not in {field for line in valid for field in line}:
        raise SystemExit("profile signature does not match the pinned founder signer")
    fingerprint_line = (profile_dir / "network-profile.fingerprint").read_text().splitlines()
    if len(fingerprint_line) != 1:
        raise SystemExit("invalid profile fingerprint record")
    fields = fingerprint_line[0].split()
    if len(fields) != 2 or fields[1] != "network-profile.json" or len(fields[0]) != 64:
        raise SystemExit("invalid profile fingerprint record")
    fingerprint = fields[0]
    profile = json.loads((profile_dir / "network-profile.json").read_text())
    current = report.get("profile_fingerprint")
    if current and fingerprint != current:
        raise SystemExit(
            "refusing profile/checkpoint replacement: authenticated descendant "
            "migration is not implemented; preserve durable trust state"
        )
    registry = report["registry"]
    for number in range(1, 5):
        text = provision.config_text(
            profile, fingerprint, registry,
            f"/state/node-{number}/home/.local/share/dainet",
            f"/state/node-{number}/cache", f"/state/node-{number}/run/control.sock",
            30400 + number, 26700 + number,
        )
        path = state / f"node-{number}/dainet.toml"
        atomic(path, text)
        provision.run([provision.CLI, "--config", path, "config", "validate"])
    local_path = state / "local-host-production.toml"
    atomic(local_path, provision.config_text(
        profile, fingerprint, registry,
        "/var/lib/dainet", "/var/cache/dainet/models", "/run/dainet/control.sock", 30333,
    ))
    provision.run([provision.CLI, "--config", local_path, "config", "validate"])
    compose_env = dict(os.environ, FOUNDER_STATE=str(state), FOUNDER_UID=str(os.getuid()), FOUNDER_GID=str(os.getgid()))
    provision.run([
        "docker", "compose", "-f", provision.COMPOSE, "up", "--pull", "never", "--no-build", "-d", "--force-recreate",
    ], env=compose_env, capture=False, timeout=180)
    provision.host_command([
        "/usr/bin/install", "-o", "root", "-g", "root", "-m", "0644", str(local_path), "/etc/dainet/config.toml",
    ], capture=False)
    provision.host_command(["/usr/bin/systemctl", "restart", "dainet.service"], capture=False)
    report.setdefault("profile_applications", []).append({
        "profile_directory": str(profile_dir.relative_to(state)),
        "profile_fingerprint": fingerprint,
        "checkpoint_height": profile["checkpoint_height"],
        "signer": signer,
        "trust_state_reset": False,
    })
    report["profile_fingerprint"] = fingerprint
    report["checkpoint_height"] = profile["checkpoint_height"]
    report["trusted_checkpoint"] = profile["trusted_checkpoint"]
    report["current_profile_directory"] = str(profile_dir.relative_to(state))
    atomic(report_path, json.dumps(report, indent=2) + "\n", 0o644)
    print(json.dumps(report["profile_applications"][-1], indent=2))


if __name__ == "__main__":
    main()
