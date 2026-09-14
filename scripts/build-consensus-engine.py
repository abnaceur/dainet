#!/usr/bin/env python3
"""Build the pinned experimental engine locally; never install or expose it."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
GO_ARCHIVE = "go1.26.8.linux-amd64.tar.gz"
GO_SHA = "d0f743b33e8d8945e6b1f432edd15785c70507121d6e2a723b21285eddf8b57b"
SOURCE_COMMIT = "baaa61e6398fa71349f7a1e7f5d3eb17711a584b"
SOURCE_SHA = "4110a7843762ced5d5b7bc759b90a7c5c7ab50e543bc4b981a2ed1312baaccbf"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def fetch(url, path, expected, maximum):
    if not path.exists():
        temporary = path.with_suffix(".partial")
        try:
            with urllib.request.urlopen(url, timeout=60) as response, temporary.open("wb") as out:
                size = 0
                while chunk := response.read(1024 * 1024):
                    size += len(chunk)
                    if size > maximum:
                        raise ValueError("download exceeds bound")
                    out.write(chunk)
            if digest(temporary) != expected:
                raise ValueError("download checksum mismatch")
            temporary.replace(path)
        finally:
            temporary.unlink(missing_ok=True)
    if digest(path) != expected:
        raise ValueError(f"cached checksum mismatch: {path.name}")


def extract(archive, directory):
    # These fixed archives need only regular files/directories. Reject links,
    # devices and traversal, including in Python versions without filter='data'.
    with tarfile.open(archive) as source:
        for item in source:
            target = (directory / item.name).resolve()
            if not target.is_relative_to(directory.resolve()):
                raise ValueError("archive traversal")
            if item.isdir():
                target.mkdir(parents=True, exist_ok=True)
            elif item.isfile():
                target.parent.mkdir(parents=True, exist_ok=True)
                with source.extractfile(item) as data, target.open("wb") as out:
                    shutil.copyfileobj(data, out)
                target.chmod(0o755 if item.mode & 0o111 else 0o644)
            else:
                raise ValueError("unexpected archive object")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / ".build/tools/cometbft-v0.38.25")
    args = parser.parse_args()
    if os.uname().sysname != "Linux" or os.uname().machine != "x86_64":
        raise SystemExit("experimental build supports Linux x86_64 only")
    cache = ROOT / ".build/consensus-build"
    cache.mkdir(parents=True, exist_ok=True)
    go_archive = cache / GO_ARCHIVE
    source_archive = cache / "cometbft-source.tar.gz"
    fetch("https://go.dev/dl/" + GO_ARCHIVE, go_archive, GO_SHA, 150_000_000)
    fetch("https://codeload.github.com/cometbft/cometbft/tar.gz/" + SOURCE_COMMIT,
          source_archive, SOURCE_SHA, 100_000_000)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="engine-build-", dir=cache) as folder:
        build = Path(folder)
        extract(go_archive, build)
        extract(source_archive, build)
        source = build / ("cometbft-" + SOURCE_COMMIT)
        env = dict(os.environ, GOTOOLCHAIN="local", GOMODCACHE=str(ROOT / ".build/go-mod"),
                   GOCACHE=str(ROOT / ".build/go-cache"), CGO_ENABLED="0")
        subprocess.run([str(build / "go/bin/go"), "build", "-mod=readonly", "-trimpath",
                        "-buildvcs=false", "-o", str(args.output.resolve()), "./cmd/cometbft"],
                       cwd=source, env=env, check=True, timeout=900)
        subprocess.run([str(build / "go/bin/go"), "mod", "verify"], cwd=source, env=env,
                       check=True, timeout=180)
        shutil.copyfile(source / "LICENSE", Path(str(args.output) + ".LICENSE"))
    metadata = {"purpose": "experimental local integration, not production release",
                "version": "0.38.25", "source_commit": SOURCE_COMMIT,
                "source_archive_sha256": SOURCE_SHA, "go_archive": GO_ARCHIVE,
                "go_archive_sha256": GO_SHA, "binary_sha256": digest(args.output),
                "cgo_enabled": False, "dependency_integrity": "upstream go.sum and go mod verify"}
    Path(str(args.output) + ".build.json").write_text(json.dumps(metadata, indent=2) + "\n")
    print(json.dumps(metadata), flush=True)


if __name__ == "__main__":
    main()
