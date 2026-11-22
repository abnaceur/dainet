#!/usr/bin/env python3
"""Inspect an extracted desktop/operator candidate and run its decision tools."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import py_compile
import stat
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parent.parent
EXPECTED_TOOLS = {
    "dainet-finality-source",
    "dainet-profile-generate",
    "dainet-public-bootstrap",
    "dainet-reference-adjudicate",
    "dainet-reference-adjudicate-aggregate",
    "dainet-reference-adjudicate-transaction",
    "dainet-reference-aggregate",
    "dainet-reference-challenge",
    "dainet-reference-evidence",
    "dainet-reference-finalized-state",
    "dainet-reference-review",
    "dainet-reference-review-transaction",
    "dainet-reference-submit",
}


def digest(path: Path) -> str:
    value = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            value.update(chunk)
    return value.hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    args = parser.parse_args()
    supplied = Path(os.path.abspath(args.package))
    assert supplied.is_file() and not supplied.is_symlink() and supplied.suffix == ".deb"
    package = supplied.resolve(strict=True)

    checksum = Path(str(package) + ".sha256")
    build_metadata = Path(str(package) + ".build.json")
    assert checksum.is_file() and not checksum.is_symlink()
    assert build_metadata.is_file() and not build_metadata.is_symlink()
    fields = checksum.read_text().strip().split()
    assert len(fields) == 2 and fields[1] == package.name and fields[0] == digest(package)
    metadata = json.loads(build_metadata.read_text())
    assert metadata["desktop_candidate"] is True
    assert metadata["public_operator_tools"] is True
    assert metadata["signing"] == "unsigned until sign-release.sh is invoked"
    assert metadata["source_files"] and all(len(value)==64 for value in metadata["source_files"].values())
    assert metadata["source_tree_sha256"] == hashlib.sha256(json.dumps(metadata["source_files"],sort_keys=True,separators=(',',':')).encode()).hexdigest()
    assert metadata["cargo_lock_sha256"] == digest(ROOT / "Cargo.lock")
    assert metadata["source_commit"] == subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
    ).strip()
    version = subprocess.check_output(
        ["dpkg-deb", "-f", package, "Version"], text=True
    ).strip()
    assert version == metadata["package_version"]

    subprocess.run(
        [
            "cargo",
            "build",
            "--locked",
            "-p",
            "dainet-reference-execution",
            "--example",
            "controlled-decision-workflow",
        ],
        cwd=ROOT,
        check=True,
    )
    with tempfile.TemporaryDirectory(prefix="dainet-public-package-") as name:
        stage = Path(name)
        subprocess.run(["dpkg-deb", "-x", package, stage], check=True)
        for path in stage.rglob("*"):
            mode = path.lstat().st_mode
            assert not stat.S_ISLNK(mode) and mode & 0o022 == 0, path

        assert subprocess.check_output(
            [stage / "usr/bin/dainet", "--version"], text=True
        ).startswith("dainet ")
        assert subprocess.check_output(
            [stage / "usr/bin/dainetd", "--version"], text=True
        ).startswith("dainetd ")
        subprocess.run([stage / "usr/bin/dainet", "--config", stage / "etc/dainet/config.toml", "config", "validate"],check=True,capture_output=True)
        for document in ["PUBLIC_IMPLEMENTATION_STATUS.md", "PUBLIC_LAUNCH_REQUIREMENTS.md", "CREDIT_POLICY.md", "DURABLE_CLIENT_TRUST.md", "MANAGEMENT_API.md", "CONCURRENT_SERVICE_CATALOG.md", "FUNDED_CUSTODY_PLANS.md", "OWNER_CACHE_REPAIR.md", "GOVERNED_ASSIGNMENT_ROTATION.md"]:
            assert (stage / "usr/share/doc/dainet" / document).is_file()
        for name in ["dainet", "dainetd"]:
            assert digest(stage / "usr/bin" / name) == digest(ROOT / "target/x86_64-unknown-linux-musl/release" / name)
        desktop = stage / "usr/lib/dainet/desktop"
        bytecode = stage / "bytecode"
        bytecode.mkdir()
        for index, path in enumerate(desktop.glob("*.py")):
            py_compile.compile(
                str(path), cfile=str(bytecode / f"{index}.pyc"), doraise=True
            )

        operator = stage / "usr/lib/dainet/operator"
        tools = {path.name for path in operator.iterdir()}
        expected = set(EXPECTED_TOOLS)
        if "scripts/public-network.py" in metadata["source_files"]:
            expected.update({"dainet-consensus-adapter", "dainet-work-commitments"})
            for name in ("public-network.py", "public_node_config.py"):
                assert digest(operator / name) == metadata["source_files"]["scripts/" + name]
                tools.remove(name)
            subprocess.run([operator / "public-network.py", "--help"], check=True,
                           env=dict(os.environ, PYTHONDONTWRITEBYTECODE="1"), stdout=subprocess.DEVNULL)
            commitments = json.loads(subprocess.check_output(
                [operator / "dainet-work-commitments", "inference", "blake3:" + "01" * 32]))
            assert commitments["model"] == "01" * 32 and len(commitments["runtime"]) == len(commitments["suite"]) == 64
        assert tools == expected, tools
        release = ROOT / "target/x86_64-unknown-linux-musl/release"
        for name in tools:
            installed = operator / name
            built = release / name
            assert installed.is_file() and os.access(installed, os.X_OK)
            assert digest(installed) == digest(built), name

        environment = dict(os.environ, DAINET_OPERATOR_DIR=str(operator))
        subprocess.run(
            [ROOT / "target/debug/examples/controlled-decision-workflow"],
            env=environment,
            check=True,
        )

    print("PACKAGED_PUBLIC_OPERATOR_CONTROLLED_WORKFLOW_PASS")
    print(
        "scope=extracted candidate; not installed systemd, independent operator, "
        "public network, production, or external acceptance evidence"
    )
    print(f"package_version={version} dirty={metadata['dirty']}")


if __name__ == "__main__":
    main()
