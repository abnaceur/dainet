#!/usr/bin/env python3
"""Exercise one physical-host peer and two KVM VM peers on a private network.

This is controlled local engineering evidence.  It does not represent independent
operators, Internet reachability, or public-production acceptance.
"""

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import shlex
import signal
import socket
import subprocess
import sys
import time


ROOT = Path(__file__).resolve().parent.parent
VM_IMAGE = ROOT / ".build/vm-images/noble.qcow2"
RUNNER_IMAGE = "dainet-vm-test:bookworm"
HOST_CLI = ROOT / "target/x86_64-unknown-linux-musl/release/dainet"
HOST_DAEMON = ROOT / "target/x86_64-unknown-linux-musl/release/dainetd"
RUNTIME_FIXTURES = ROOT / ".build/runtime-fixtures.tar"
SMOLLM = ROOT / ".build/smollm2-135m"
SIGNING_KEYRING = ROOT / ".dainet-founder/network/profile-signing-public.gpg"


def run(command, *, check=True, timeout=None, capture=True, env=None):
    value = subprocess.run(
        [str(part) for part in command],
        check=False,
        text=True,
        capture_output=capture,
        timeout=timeout,
        env=env,
    )
    if check and value.returncode:
        raise RuntimeError(
            f"command failed ({value.returncode}): {shlex.join(map(str, command))}\n"
            f"{value.stdout[-4000:]}\n{value.stderr[-4000:]}"
        )
    return value


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def wait_for(test, reason, seconds=90):
    end = time.monotonic() + seconds
    last_error = None
    while time.monotonic() < end:
        try:
            if test():
                return
        except (RuntimeError, ValueError, KeyError, json.JSONDecodeError) as error:
            last_error = error
        time.sleep(0.5)
    suffix = f": {last_error}" if last_error else ""
    raise AssertionError(f"timed out waiting for {reason}{suffix}")


def verify_inputs(package_version):
    required = [
        VM_IMAGE,
        VM_IMAGE.with_suffix(".source"),
        HOST_CLI,
        HOST_DAEMON,
        RUNTIME_FIXTURES,
        SMOLLM / "import.json",
        SMOLLM / "model.safetensors",
        SIGNING_KEYRING,
        ROOT / "dist/install.py",
        ROOT / "dist" / f"dainet_{package_version}_amd64.deb",
    ]
    for path in required:
        if not path.is_file():
            raise FileNotFoundError(path)
    package = required[-1]
    for suffix in (".sha256", ".sha256.asc"):
        if not Path(str(package) + suffix).is_file():
            raise FileNotFoundError(str(package) + suffix)
    digest = hashlib.sha256()
    with VM_IMAGE.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    expected = VM_IMAGE.with_suffix(".source").read_text().splitlines()[1]
    if digest.hexdigest() != expected:
        raise RuntimeError("base VM image digest does not match its recorded source")
    run(["docker", "image", "inspect", RUNNER_IMAGE])
    if not Path("/dev/kvm").exists():
        raise RuntimeError("/dev/kvm is unavailable")


GUEST_RAM_MIB = 4096
GUEST_LIMIT_MIB = GUEST_RAM_MIB + 512


def check_guest_capacity(count):
    available_kib = next(int(line.split()[1]) for line in Path('/proc/meminfo').read_text().splitlines()
                         if line.startswith('MemAvailable:'))
    # Include QEMU overhead and leave room for validators, the controller and desktop.
    required_mib = count * GUEST_LIMIT_MIB + 4096
    if available_kib // 1024 < required_mib:
        raise RuntimeError(f'{count} new guests require {required_mib} MiB available; host has {available_kib // 1024} MiB')


class Guest:
    def __init__(self, state, index, ssh_port, peer_port, run_id):
        self.index = index
        self.ssh_port = ssh_port
        self.peer_port = peer_port
        self.folder = state / f"vm{index}"
        self.folder.mkdir(mode=0o700)
        self.container = f"dainet-three-peer-{run_id}-vm{index}"
        self.ssh_key = self.folder / "ssh"
        run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", self.ssh_key])
        cloud = {
            "users": [
                {
                    "name": "tester",
                    "shell": "/bin/bash",
                    "sudo": "ALL=(ALL) NOPASSWD:ALL",
                    "ssh_authorized_keys": [
                        self.ssh_key.with_suffix(".pub").read_text().strip()
                    ],
                }
            ],
            "ssh_pwauth": False,
            "disable_root": True,
            "package_update": False,
            "package_upgrade": False,
        }
        (self.folder / "user-data").write_text("#cloud-config\n" + json.dumps(cloud))
        (self.folder / "meta-data").write_text(
            f"instance-id: {run_id}-vm{index}\nlocal-hostname: dainet-vm{index}\n"
        )
        self._runner(
            "cloud-localds",
            self.folder / "seed.img",
            self.folder / "user-data",
            self.folder / "meta-data",
        )
        self._runner(
            "qemu-img",
            "create",
            "-f",
            "qcow2",
            "-F",
            "qcow2",
            "-b",
            VM_IMAGE,
            self.folder / "disk.qcow2",
            "8G",
        )
        kvm_gid = os.stat("/dev/kvm").st_gid
        uid_gid = f"{os.getuid()}:{os.getgid()}"
        command = [
            "docker",
            "run",
            "-d",
            "--name",
            self.container,
            "--memory", f"{GUEST_LIMIT_MIB}m",
            "--memory-swap", f"{GUEST_LIMIT_MIB}m",
            "--network",
            "host",
            "--device",
            "/dev/kvm",
            "--group-add",
            str(kvm_gid),
            "--user",
            uid_gid,
            "-v",
            f"{ROOT}:/workspace",
            "-w",
            "/workspace",
            RUNNER_IMAGE,
            "qemu-system-x86_64",
            "-enable-kvm",
            "-cpu",
            "host",
            "-m",
            str(GUEST_RAM_MIB),
            "-smp",
            "2",
            "-nographic",
            "-monitor",
            "none",
            "-drive",
            f"file={self._container_path(self.folder / 'disk.qcow2')},if=virtio",
            "-drive",
            f"file={self._container_path(self.folder / 'seed.img')},if=virtio,format=raw",
            "-netdev",
            (
                f"user,id=wan,hostfwd=tcp:127.0.0.1:{ssh_port}-:22,"
                f"hostfwd=tcp:127.0.0.1:{peer_port}-:4011"
            ),
            "-device",
            f"virtio-net-pci,netdev=wan,mac=52:54:00:da:30:{index:02x}",
        ]
        run(command)
        self.ssh = [
            "ssh",
            "-i",
            str(self.ssh_key),
            "-p",
            str(ssh_port),
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            f"UserKnownHostsFile={self.folder / 'known_hosts'}",
            "-o",
            "ConnectTimeout=3",
            "-o",
            "BatchMode=yes",
            "-o",
            "IdentitiesOnly=yes",
            "tester@127.0.0.1",
        ]

    def _container_path(self, path):
        return Path("/workspace") / path.relative_to(ROOT)

    def _runner(self, *command):
        run(
            [
                "docker",
                "run",
                "--rm",
                "--user",
                f"{os.getuid()}:{os.getgid()}",
                "-v",
                f"{ROOT}:/workspace",
                "-w",
                "/workspace",
                RUNNER_IMAGE,
                *[self._container_path(part) if isinstance(part, Path) else part for part in command],
            ]
        )

    def command(self, *command, check=True, timeout=180):
        value = run(
            [*self.ssh, shlex.join(map(str, command))],
            check=False,
            timeout=timeout,
        )
        if check and value.returncode:
            raise RuntimeError(
                f"VM {self.index} command failed: {shlex.join(map(str, command))}\n"
                f"{value.stdout[-4000:]}\n{value.stderr[-4000:]}"
            )
        return value

    def cli(self, *command, check=True, timeout=600):
        return self.command("sudo", "dainet", *command, check=check, timeout=timeout)

    def copy_to(self, *paths):
        run(
            [
                "scp",
                "-q",
                "-i",
                self.ssh_key,
                "-P",
                str(self.ssh_port),
                "-o",
                f"UserKnownHostsFile={self.folder / 'known_hosts'}",
                "-o",
                "BatchMode=yes",
                "-o",
                "IdentitiesOnly=yes",
                *paths,
                "tester@127.0.0.1:/tmp/dainet-test/",
            ],
            timeout=300,
        )

    def copy_from(self, remote, destination):
        run(
            [
                "scp",
                "-q",
                "-r",
                "-i",
                self.ssh_key,
                "-P",
                str(self.ssh_port),
                "-o",
                f"UserKnownHostsFile={self.folder / 'known_hosts'}",
                "-o",
                "BatchMode=yes",
                "-o",
                "IdentitiesOnly=yes",
                f"tester@127.0.0.1:{remote}",
                destination,
            ],
            timeout=300,
        )

    def write_root_file(self, path, content, mode="0644"):
        encoded = base64.b64encode(content.encode()).decode()
        script = (
            "import base64,os;from pathlib import Path;"
            f"p=Path({path!r});p.write_bytes(base64.b64decode({encoded!r}));"
            f"os.chmod(p,{int(mode, 8)})"
        )
        self.command("sudo", "python3", "-c", script)

    def wait_ready_and_install(self, package_version):
        wait_for(
            lambda: self.command("true", check=False, timeout=10).returncode == 0,
            f"VM {self.index} SSH",
            seconds=240,
        )
        self.command("sudo", "cloud-init", "status", "--wait", timeout=180)
        self.command("mkdir", "-p", "/tmp/dainet-test")
        package = ROOT / "dist" / f"dainet_{package_version}_amd64.deb"
        self.copy_to(
            str(package),
            str(package) + ".sha256",
            str(package) + ".sha256.asc",
            ROOT / "dist/install.py",
            SIGNING_KEYRING,
            RUNTIME_FIXTURES,
        )
        self.command(
            "sudo",
            "python3",
            "/tmp/dainet-test/install.py",
            f"/tmp/dainet-test/{package.name}",
            "--version",
            package_version,
            "--keyring",
            f"/tmp/dainet-test/{SIGNING_KEYRING.name}",
            timeout=600,
        )
        self.command(
            "tar", "-xf", "/tmp/dainet-test/runtime-fixtures.tar", "-C", "/tmp/dainet-test", timeout=180
        )
        self.command("sudo", "apt-get", "update", timeout=300)
        self.command(
            "sudo",
            "apt-get",
            "-y",
            "--no-install-recommends",
            "install",
            "python3-venv",
            timeout=300,
        )
        self.command(
            "sudo",
            "dainet-install-runtime",
            "--offline",
            "--wheelhouse",
            "/tmp/dainet-test/ml-wheels",
            timeout=600,
        )
        self.identity = json.loads(self.cli("identity", "show", "--json").stdout)
        print(
            f"VM {self.index}: signed package, offline runtime, and identity ready "
            f"({self.identity['peer_id']})",
            flush=True,
        )

    def logs(self):
        service = self.command(
            "sudo",
            "journalctl",
            "--no-pager",
            "-n",
            "60",
            "-u",
            "dainet",
            "-u",
            "dainet-runtime",
            check=False,
            timeout=20,
        ).stdout
        console = run(["docker", "logs", "--tail", "60", self.container], check=False).stdout
        return f"service log:\n{service[-8000:]}\nconsole log:\n{console[-4000:]}"

    def close(self):
        run(["docker", "rm", "-f", self.container], check=False)


def config_text(*, data, cache, socket_path, sharing, listen, bootstrap, allowlist, proposer, validators):
    return f'''schema_version = 1
mode = "private"
production_enabled = false
sharing = {str(sharing).lower()}
data_dir = {json.dumps(str(data))}
cache_dir = {json.dumps(str(cache))}
socket_path = {json.dumps(str(socket_path))}

[network]
mode = "private"
serve_storage = true
serve_compute = {str(sharing).lower()}
listen = {json.dumps(listen)}
bootstrap = {json.dumps(bootstrap)}
allowlist = {json.dumps(allowlist)}

[resources]
enabled = {str(sharing).lower()}
cores = 2
ram_bytes = 3221225472
reserve_ram_bytes = 268435456
max_jobs = 1
max_seconds = 600
pause_on_battery = false
ingress_bytes_per_second = 67108864
egress_bytes_per_second = 67108864

[registry]
network = "controlled-three-peer"
proposers = {json.dumps([proposer])}
validators = {json.dumps(validators)}
quorum = 2
allow_validation = true
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package-version", default="0.2.0~public5vm2")
    parser.add_argument(
        "--keep-running",
        action="store_true",
        help="leave the tested host daemon and VM containers running",
    )
    args = parser.parse_args()
    check_guest_capacity(2)
    verify_inputs(args.package_version)

    run_id = time.strftime("%Y%m%d-%H%M%S")
    state = ROOT / ".build/three-peer-host-vms" / run_id
    state.mkdir(parents=True, mode=0o700)
    host_ssh_ports = [free_port(), free_port()]
    vm_peer_ports = [free_port(), free_port()]
    host_peer_port = free_port()
    guests = []
    host_process = None
    host_log = None
    success = False
    evidence = {"classification": "controlled local engineering evidence", "run_id": run_id}

    try:
        for index in (1, 2):
            guests.append(
                Guest(
                    state,
                    index,
                    host_ssh_ports[index - 1],
                    vm_peer_ports[index - 1],
                    run_id,
                )
            )
        for guest in guests:
            guest.wait_ready_and_install(args.package_version)

        host = state / "host"
        host.mkdir(mode=0o700)
        host_config = host / "config.toml"
        host_data = host / "data"
        host_cache = host / "models"
        # Linux limits Unix-domain socket paths to roughly 108 bytes.  Keep the
        # runtime endpoint short even though retained evidence has a descriptive
        # path under .build.
        host_runtime = Path("/tmp") / f"dainet-3p-{run_id}"
        for directory in (host_data, host_cache, host_runtime):
            directory.mkdir(mode=0o700)
        # Use init only to create a correctly permissioned local identity, then
        # install the fully explicit controlled-test configuration.
        env = os.environ.copy()
        env["XDG_DATA_HOME"] = str(host / "xdg-data")
        env["XDG_CACHE_HOME"] = str(host / "xdg-cache")
        env["XDG_RUNTIME_DIR"] = str(host_runtime)
        for directory in (host / "xdg-data", host / "xdg-cache"):
            directory.mkdir(mode=0o700)
        run(
            [HOST_CLI, "--config", host_config, "init", "--user"],
            capture=True,
            env=env,
        )
        generated = json.loads(
            run([HOST_CLI, "--config", host_config, "identity", "show", "--json"]).stdout
        )
        generated_data = host / "xdg-data/dainet"
        (generated_data / "identity.key").replace(host_data / "identity.key")

        identities = [generated["node_id"], *[g.identity["node_id"] for g in guests]]
        host_bootstrap = [
            f"/ip4/127.0.0.1/tcp/{guest.peer_port}/p2p/{guest.identity['peer_id']}"
            for guest in guests
        ]
        host_config.write_text(
            config_text(
                data=host_data,
                cache=host_cache,
                socket_path=host_runtime / "control.sock",
                sharing=False,
                listen=[f"/ip4/127.0.0.1/tcp/{host_peer_port}"],
                bootstrap=host_bootstrap,
                allowlist=identities,
                proposer=generated["node_id"],
                validators=[guest.identity["node_id"] for guest in guests],
            )
        )
        host_config.chmod(0o600)

        for position, guest in enumerate(guests):
            other = guests[1 - position]
            guest_config = config_text(
                data="/var/lib/dainet",
                cache="/var/cache/dainet/models",
                socket_path="/run/dainet/control.sock",
                sharing=True,
                listen=["/ip4/10.0.2.15/tcp/4011"],
                bootstrap=[
                    f"/ip4/10.0.2.2/tcp/{host_peer_port}/p2p/{generated['peer_id']}",
                    f"/ip4/10.0.2.2/tcp/{other.peer_port}/p2p/{other.identity['peer_id']}",
                ],
                allowlist=identities,
                proposer=generated["node_id"],
                validators=[g.identity["node_id"] for g in guests],
            )
            guest.write_root_file("/etc/dainet/config.toml", guest_config)
            guest.cli("config", "validate")

        run([HOST_CLI, "--config", host_config, "config", "validate"])
        host_log = (host / "daemon.log").open("w")
        host_process = subprocess.Popen(
            [HOST_DAEMON, "--config", host_config],
            stdout=host_log,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        (host / "daemon.pid").write_text(f"{host_process.pid}\n")
        for guest in guests:
            guest.command("sudo", "systemctl", "restart", "dainet-runtime", "dainet")

        def host_cli(*command, check=True, timeout=600):
            return run(
                [HOST_CLI, "--config", host_config, *command],
                check=check,
                timeout=timeout,
            )

        wait_for(
            lambda: all(
                len(json.loads(g.cli("peer", "list", "--json").stdout)["peers"]) >= 2
                for g in guests
            )
            and len(json.loads(host_cli("peer", "list", "--json").stdout)["peers"]) >= 2,
            "encrypted discovery among all three peers",
            seconds=180,
        )
        print("THREE_PEER_ENCRYPTED_DISCOVERY_PASS", flush=True)

        smol_spec = json.loads((SMOLLM / "import.json").read_text())
        if smol_spec.get("validation_suite") != "local-owner-smollm2-v1":
            raise AssertionError("unexpected source SmolLM2 validation boundary")
        smol_spec["validation_suite"] = "smollm2-pinned-greedy-v1"
        (state / "smollm-network-import.json").write_text(
            json.dumps(smol_spec, indent=2) + "\n"
        )
        smol_root = json.loads(
            host_cli(
                "model",
                "import",
                state / "smollm-network-import.json",
                SMOLLM,
            ).stdout
        )["root"]
        proposed = json.loads(host_cli("model", "propose", smol_root).stdout)
        if proposed["state"] != "pending":
            raise AssertionError(proposed)
        for guest in guests:
            guest.cli("model", "fetch", smol_root, generated["peer_id"])
            guest.cli("model", "sync", smol_root, generated["peer_id"])
            validation = json.loads(guest.cli("model", "validate", smol_root, timeout=900).stdout)
            if validation["approvals"] != 1:
                raise AssertionError(validation)
        providers = ",".join(g.identity["peer_id"] for g in guests)
        for guest, other in ((guests[0], guests[1]), (guests[1], guests[0])):
            admitted = json.loads(
                guest.cli("model", "sync", smol_root, other.identity["peer_id"]).stdout
            )
            if admitted["state"] != "admitted":
                raise AssertionError(admitted)
        host_admission = json.loads(host_cli("model", "sync", smol_root, providers).stdout)
        if host_admission["state"] != "admitted":
            raise AssertionError(host_admission)
        wait_for(
            lambda: all(
                any(
                    peer["peer_id"] == other.identity["peer_id"]
                    and peer["connected"]
                    and peer["compute"]
                    for peer in json.loads(guest.cli("peer", "list", "--json").stdout)["peers"]
                )
                for guest, other in ((guests[0], guests[1]), (guests[1], guests[0]))
            ),
            "both VM compute advertisements",
            seconds=90,
        )
        prompt = "Reply with one short word for the color of a clear daytime sky."
        answer = guests[0].cli(
            "job",
            "submit",
            smol_root,
            prompt,
            "--mode",
            "community",
            "--providers",
            guests[1].identity["peer_id"],
            "--max-tokens",
            "4",
            "--budget",
            "4",
            timeout=900,
        ).stdout.strip()
        if not answer:
            raise AssertionError("SmolLM2 remote inference returned empty output")
        receipts = json.loads(guests[0].cli("credits", "receipts").stdout)
        if not receipts or not receipts[0]["acknowledged"]:
            raise AssertionError("remote inference lacks an acknowledged signed receipt")
        print(f"SMOLLM2_REMOTE_INFERENCE_PASS output={json.dumps(answer)}", flush=True)

        guests[0].command(
            "/opt/dainet/runtime/venv/bin/python3",
            "/usr/lib/dainet/runtime/make_fixture.py",
            "/tmp/dainet-test/pipeline",
            "--pipeline",
        )
        pipeline_folder = state / "pipeline"
        guests[0].copy_from("/tmp/dainet-test/pipeline", state)
        pipeline_root = json.loads(
            host_cli(
                "model",
                "import",
                pipeline_folder / "import.json",
                pipeline_folder,
            ).stdout
        )["root"]
        host_cli("model", "propose", pipeline_root)
        for guest in guests:
            guest.cli("model", "fetch", pipeline_root, generated["peer_id"])
            guest.cli("model", "sync", pipeline_root, generated["peer_id"])
            validation = json.loads(guest.cli("model", "validate", pipeline_root).stdout)
            if validation["approvals"] != 1:
                raise AssertionError(validation)
        for guest, other in ((guests[0], guests[1]), (guests[1], guests[0])):
            guest.cli("model", "sync", pipeline_root, other.identity["peer_id"])
        host_cli("model", "sync", pipeline_root, providers)
        for guest, stage in ((guests[0], 1), (guests[1], 2)):
            guest.cli("model", "unpin", pipeline_root)
            guest.cli("model", "gc")
            guest.cli("model", "fetch", pipeline_root, generated["peer_id"], "--stage", str(stage))
            manifest = json.loads(guest.cli("model", "inspect", pipeline_root).stdout)
            absent = [
                chunk["hash"][7:]
                for artifact in manifest["artifacts"]
                if artifact["path"] == f"stage{3 - stage}.safetensors"
                for chunk in artifact["chunks"]
            ]
            guest.command(
                "sudo",
                "python3",
                "-c",
                (
                    "from pathlib import Path;"
                    "p=Path('/var/cache/dainet/models/chunks');"
                    f"assert all(not (p/h).exists() for h in {absent!r})"
                ),
            )
        hybrid = guests[0].cli(
            "job",
            "submit",
            pipeline_root,
            "hello world",
            "--mode",
            "hybrid",
            "--providers",
            guests[1].identity["peer_id"],
            "--max-tokens",
            "2",
            "--budget",
            "2",
        ).stdout.strip()
        if hybrid != "world world":
            raise AssertionError(f"unexpected two-peer pipeline output: {hybrid!r}")
        print("TWO_PEER_PARTIAL_MODEL_HYBRID_EXECUTION_PASS", flush=True)

        evidence.update(
            {
                "host": generated,
                "vms": [guest.identity for guest in guests],
                "ports": {
                    "host_peer": host_peer_port,
                    "vm_ssh": host_ssh_ports,
                    "vm_peer": vm_peer_ports,
                },
                "smollm_root": smol_root,
                "smollm_output": answer,
                "pipeline_root": pipeline_root,
                "pipeline_output": hybrid,
                "pipeline_storage": {
                    "vm1": "stage1-only",
                    "vm2": "stage2-only",
                },
                "package_version": args.package_version,
                "source_commit": run(["git", "rev-parse", "HEAD"]).stdout.strip(),
                "containers": [guest.container for guest in guests],
                "host_daemon_pid": host_process.pid,
                "passed": True,
            }
        )
        (state / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")
        latest = state.parent / "latest"
        if latest.is_symlink():
            latest.unlink()
        if not latest.exists():
            latest.symlink_to(state.name)
        success = True
        print(f"THREE_PEER_CONTROLLED_TEST_PASS evidence={state / 'evidence.json'}", flush=True)
        if args.keep_running:
            print("Peers left running; VM disks and logs are retained in " + str(state), flush=True)
    except Exception:
        evidence["passed"] = False
        (state / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")
        for guest in guests:
            try:
                print(f"\nVM {guest.index} diagnostic tail:\n{guest.logs()}", file=sys.stderr)
            except Exception as log_error:
                print(f"unable to collect VM {guest.index} logs: {log_error}", file=sys.stderr)
        if host_log:
            host_log.flush()
            try:
                print((state / "host/daemon.log").read_text()[-8000:], file=sys.stderr)
            except OSError:
                pass
        raise
    finally:
        keep = success and args.keep_running
        if not keep:
            for guest in guests:
                guest.close()
            if host_process and host_process.poll() is None:
                os.killpg(host_process.pid, signal.SIGTERM)
                try:
                    host_process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    os.killpg(host_process.pid, signal.SIGKILL)
                    host_process.wait()
        if host_log:
            host_log.close()


if __name__ == "__main__":
    main()
