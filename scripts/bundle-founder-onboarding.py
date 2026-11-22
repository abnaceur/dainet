#!/usr/bin/env python3
"""Build a deterministic, secret-free founder-network onboarding bundle."""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
MAX_FILE = 32 * 1024 * 1024


def regular_bytes(path, maximum=MAX_FILE):
    metadata = path.lstat()
    if not path.is_file() or path.is_symlink() or metadata.st_size > maximum:
        raise ValueError(f"unsafe onboarding input: {path}")
    return path.read_bytes()


def verify_signatures(state, signer, pairs):
    with tempfile.TemporaryDirectory(prefix="dainet-profile-verify-") as home:
        os.chmod(home, 0o700)
        subprocess.run(
            ["gpg", "--homedir", home, "--batch", "--import", str(state / "network/profile-signing-public.asc")],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        for signature, signed in pairs:
            status = subprocess.check_output(
                [
                    "gpg", "--homedir", home, "--batch", "--status-fd", "1", "--verify",
                    str(signature), str(signed),
                ],
                text=True,
                stderr=subprocess.DEVNULL,
            )
            valid = [line.split() for line in status.splitlines() if " VALIDSIG " in line]
            if not valid or signer not in {field for line in valid for field in line}:
                raise ValueError(f"signature does not match the reported founder key: {signed}")


def add_bytes(archive, name, data, mode=0o644):
    info = tarfile.TarInfo(name)
    info.size = len(data)
    info.mode = mode
    info.mtime = 0
    info.uid = 0
    info.gid = 0
    info.uname = "root"
    info.gname = "root"
    archive.addfile(info, io.BytesIO(data))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--state-dir", type=Path, default=ROOT / ".dainet-founder")
    parser.add_argument("--package", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    state = args.state_dir.resolve()
    report = json.loads(regular_bytes(state / "deployment-report.json", 262_144))
    profile_dir = (state / report.get("current_profile_directory", "network")).resolve()
    network = (state / "network").resolve()
    if profile_dir != network and profile_dir.parent != network:
        raise ValueError("current profile must be the network directory or one direct child")
    fingerprint_record = regular_bytes(profile_dir / "network-profile.fingerprint", 256).decode()
    fields = fingerprint_record.split()
    if len(fields) != 2 or fields[1] != "network-profile.json" or fields[0] != report["profile_fingerprint"]:
        raise ValueError("profile fingerprint record does not match deployment report")
    profile = json.loads(regular_bytes(profile_dir / "network-profile.json", 32_768))
    if profile.get("schema_version") != report["genesis"]["profile_schema_version"] or profile.get("finality_sources") != []:
        raise ValueError("onboarding requires the peer-only profile for this genesis")
    package = args.package.resolve()
    build = json.loads(regular_bytes(Path(str(package) + ".build.json"), 64_000))
    if build.get("dirty") is not False or build.get("source_commit") != report["source_commit"]:
        raise ValueError("package is not the clean deployment-report source")
    package_bytes = regular_bytes(package)
    package_hash = hashlib.sha256(package_bytes).hexdigest()
    checksum = regular_bytes(Path(str(package) + ".sha256"), 1024).decode().split()
    if len(checksum) != 2 or checksum[0] != package_hash or checksum[1] != package.name:
        raise ValueError("package checksum record mismatch")
    verify_signatures(state, report["profile_signing_fingerprint"], [
        (profile_dir / "network-profile.fingerprint.asc", profile_dir / "network-profile.fingerprint"),
        (Path(str(package) + ".sha256.asc"), Path(str(package) + ".sha256")),
    ])

    inventory = {
        "status": report["status"],
        "source_commit": report["source_commit"],
        "package_version": build["package_version"],
        "package_sha256": package_hash,
        "profile_fingerprint": report["profile_fingerprint"],
        "profile_signing_fingerprint": report["profile_signing_fingerprint"],
        "genesis_sha256": report["genesis_sha256"],
        "genesis": report["genesis"],
        "checkpoint_height": report["checkpoint_height"],
        "trusted_checkpoint": report["trusted_checkpoint"],
        "bootstrap": report["bootstrap"],
        "relays": report["relays"],
        "finality_peers": report["finality_peers"],
        "validators": report["validators"],
        "registry": report["registry"],
        "limitations": report["limitations"],
    }
    inventory_bytes = (json.dumps(inventory, indent=2) + "\n").encode()
    join_config = regular_bytes(state / "local-host-production.toml", 64_000)
    parsed_config = tomllib.loads(join_config.decode())
    if (
        parsed_config.get("mode") != "production"
        or parsed_config.get("trusted_profile_fingerprint") != report["profile_fingerprint"]
        or parsed_config.get("network_profile") != profile
        or "consensus_rpc" in parsed_config
    ):
        raise ValueError("standard peer configuration does not match the signed profile")
    joining = f"""# DAInet founder-network onboarding candidate

This bundle is peer-to-peer: the production profile contains no HTTP finality
source or mandatory hosted service. Before importing anything, independently
authenticate founder signing fingerprint `{report['profile_signing_fingerprint']}`.
Verify the detached signature beside the outer archive before extracting it;
the outer signed checksum authenticates this joining guide and installer in
addition to the package and profile signatures inside.

Verify `network-profile.fingerprint.asc` against `network-profile.fingerprint`,
then use `dainet-profile-generate` in a new empty directory to independently
recompute profile fingerprint `{report['profile_fingerprint']}` from the bundled
`network-profile.json`. Verify the package checksum signature with the same
authenticated public key before running the hardened installer.

Create a dedicated binary keyring from the separately authenticated public key,
then install the exact package:

```sh
mkdir -m 0700 dainet-verify
gpg --homedir "$PWD/dainet-verify" --batch --import profile-signing-public.asc
gpg --homedir "$PWD/dainet-verify" --batch --output founder-release.gpg \
  --export {report['profile_signing_fingerprint']}
gpgv --keyring "$PWD/founder-release.gpg" \
  {package.name}.sha256.asc {package.name}.sha256
sha256sum -c {package.name}.sha256
sudo python3 install.py {package.name} --version {build['package_version']} \
  --keyring "$PWD/founder-release.gpg" --trust-for-updates
```

For a fresh desktop installation, open Settings, choose the network join action,
select `desktop-join.json`, and enter the independently verified profile fingerprint.

For manual configuration, validate `dainet-production.toml`, install it
as `/etc/dainet/config.toml` with root ownership and mode 0644, and restart
`dainet.service`. This configuration preserves the package's private node key and
state paths, disables serving by default, and joins only as a non-validator peer.
Do not overwrite an existing operator configuration without reviewing and
merging its resource policy first.

```sh
sudo dainet --config "$PWD/dainet-production.toml" config validate
sudo install -o root -g root -m 0644 dainet-production.toml /etc/dainet/config.toml
sudo systemctl restart dainet.service
sudo runuser -u dainet -- dainet --config /etc/dainet/config.toml node status --json
```

The addresses are not yet independent production infrastructure. All listed
validators/bootstrap/finality roles share one founder host and operator, and
reachability of the declared public IPv4 address requires VPN/router forwarding
that has not been verified from an unrelated Internet host. Do not describe this
bundle as P14-P18 acceptance or production signing custody.
""".encode()

    files = {
        "JOINING.md": joining,
        "desktop-join.json": json.dumps({"profile": profile, "registry": report["registry"]}).encode(),
        "network-inventory.json": inventory_bytes,
        "network-profile.json": regular_bytes(profile_dir / "network-profile.json", 32_768),
        "network-profile.fingerprint": fingerprint_record.encode(),
        "network-profile.fingerprint.asc": regular_bytes(profile_dir / "network-profile.fingerprint.asc", 16_384),
        "profile-signing-public.asc": regular_bytes(state / "network/profile-signing-public.asc", 64_000),
        "application-genesis.json": regular_bytes(state / "network/application-genesis.json", 64_000),
        "dainet-production.toml": join_config,
        "install.py": regular_bytes(ROOT / "dist/install.py", 131_072),
        package.name: package_bytes,
        package.name + ".sha256": regular_bytes(Path(str(package) + ".sha256"), 1024),
        package.name + ".sha256.asc": regular_bytes(Path(str(package) + ".sha256.asc"), 16_384),
        package.name + ".build.json": regular_bytes(Path(str(package) + ".build.json"), 64_000),
        package.name + ".cdx.json": regular_bytes(Path(str(package) + ".cdx.json")),
    }
    manifest = "".join(f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in sorted(files.items())).encode()
    files["SHA256SUMS"] = manifest

    output = args.output or ROOT / "dist" / f"dainet-founder-onboarding-{report['profile_fingerprint'][:12]}.tar.gz"
    output = output.resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    if output.exists() or output.is_symlink():
        raise ValueError(f"refusing existing output: {output}")
    descriptor = os.open(output, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o644)
    try:
        with os.fdopen(descriptor, "wb") as raw:
            with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as compressed:
                with tarfile.open(fileobj=compressed, mode="w") as archive:
                    for name, data in sorted(files.items()):
                        add_bytes(archive, f"dainet-founder-onboarding/{name}", data)
            raw.flush()
            os.fsync(raw.fileno())
    except Exception:
        output.unlink(missing_ok=True)
        raise
    bundle_hash = hashlib.sha256(output.read_bytes()).hexdigest()
    checksum_path = Path(str(output) + ".sha256")
    checksum_record = f"{bundle_hash}  {output.name}\n".encode()
    checksum_descriptor = os.open(checksum_path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o644)
    with os.fdopen(checksum_descriptor, "wb") as checksum_output:
        checksum_output.write(checksum_record)
        checksum_output.flush()
        os.fsync(checksum_output.fileno())
    print(json.dumps({"bundle": str(output), "sha256": bundle_hash, "checksum": str(checksum_path)}))


if __name__ == "__main__":
    main()
