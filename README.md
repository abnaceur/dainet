# Dainet

Run a language model on one computer, then follow a request as two Linux machines share the work. Dainet is an experimental peer-to-peer network for model distribution and inference.

<p align="center">
  <img src="docs/portfolio/dainet.webp" width="552" alt="A blue model split into cubes above three connected servers.">
</p>

[Watch the 17-second CPU demo](website/assets/portfolio-v2/local-model-demo.mp4) · [Linux setup](#linux-quick-start) · [Four-machine exercise](docs/DEMO.md) · [Source checks](#operation-and-development)

## What the demo proves

| Path | What to look for |
| --- | --- |
| Local inference | The clip shows a prompt and a response on one CPU. |
| Private network | The [demo guide](docs/DEMO.md) walks through model transfer, remote execution and a two-peer pipeline. |
| Public candidate | The [implementation record](docs/PUBLIC_IMPLEMENTATION_STATUS.md) tracks test results and the remaining release work. |

The [private protocol](docs/PROJECT_CONTRACT.md) and [public network](docs/PUBLIC_PRODUCTION_CONTRACT.md) have separate acceptance criteria. For a first run, start with the local path and use a model you have permission to share.

## Network design

In the private Linux prototype, nodes share verified model chunks, independently admit models, negotiate inference directly, execute a fixed two-stage transformer pipeline, and exchange signed provisional credits. Autonomous replica repair and sampled storage evidence are included. **M0–M10 are accepted:** source CI, all three Linux installer gates and two complete clean four-host demonstrations passed.

There is no project-operated scheduler or balance database. Bootstrap peers introduce participants. Established peers can continue without them. The verified reference backend is a generated tiny GPT-2 model. This is a protocol demonstration, not a useful trained assistant, public permissionless network, globally final credit system or confidential inference service.

The approved public-network and Linux desktop extension is in progress. See [its contract](docs/PUBLIC_PRODUCTION_CONTRACT.md) and [status](docs/PUBLIC_IMPLEMENTATION_STATUS.md). No public production network is claimed.

The native [Linux desktop manager](docs/public/DESKTOP.md) adds runtime setup,
resource controls, model inspection, streamed inference and credit history. The
confirmed [public credit policy](docs/public/CREDIT_POLICY.md) pays for useful
verified service rather than electricity or advertised capacity; funded first
contributions and optional sponsored introductions are separate. Public issuance
remains disabled. Candidate source includes governed reference settlement,
signed peer quotes, desktop/browser funding and result controls, and authenticated
expired-unfunded recovery. A separate funded content-transfer path now includes
byte-price controls, desktop review, verified peer delivery and receipt recovery;
the complete public paid
lifecycle and launch gates remain unaccepted. See the
[strict launch requirements](docs/public/PUBLIC_LAUNCH_REQUIREMENTS.md) and status
for source gaps, candidate packages and exact validation evidence.

## Open testnet

Download the Linux client and join file from the [public open-testnet download page](https://dainet.187-53-128-171.sslip.io/). The same public profile works for every participant. A new node can join after the profile is published. Download instructions are included in the client archive. Operators can generate a current profile using the [open network setup guide](docs/public/OPERATOR_GENESIS.md).

## Windows and macOS preview

DAInet Public40 has a Windows x64 installer and a macOS app for Intel and Apple
silicon. Both open the Linux desktop in QEMU. The
[platform guide](docs/public/HOST_DESKTOP.md) covers setup, downloads from a
local build, and where each platform stores the node.

## Linux quick start

Supported: Ubuntu 22.04/24.04 and Debian 12, x86_64, systemd. From a prepared release directory, review `install.py` and install the exact package with a separately trusted keyring:

```sh
sudo python3 install.py ./dainet_0.1.0~m10_amd64.deb --version '0.1.0~m10' --keyring /path/to/trusted-release.gpg
sudo dainet node status --json
sudo dainet identity show --json
```

The package creates an unprivileged service and starts with sharing disabled. [Installation](docs/INSTALL.md) covers signing, upgrades and uninstall. Development signatures verify your local build; no public release signing authority has been established. [Private networking](docs/NETWORK.md) and [model admission](docs/MODEL_ADMISSION.md) describe joining an operator-configured network. Install the isolated [CPU runtime](docs/RUNTIME.md) only on compute/validator nodes.

For a reproducible end-to-end run on four actual Linux VMs, follow [the demo](docs/DEMO.md). It includes model validation, contribution credits, local/remote/pipeline/hybrid inference, provider loss, replication repair and signed disputes. No host service or GPU driver is installed by the demo.

## Operation and development

[Operations](docs/OPERATIONS.md) · [CLI/API](docs/API_CLI.md) · [Configuration](docs/CONFIGURATION.md) · [Replication](docs/REPLICATION.md) · [Credits and reputation](docs/CREDITS_REPUTATION.md) · [Architecture](docs/ARCHITECTURE.md) · [Protocol](docs/PROTOCOL.md)

Run `./scripts/check-container.sh` for required source checks. [Development](docs/DEVELOPMENT.md) covers pinned builds, runtime fixtures and CI runners. [The contract](docs/PROJECT_CONTRACT.md) defines scope, required agent capabilities and sequential acceptance. [Status](docs/IMPLEMENTATION_STATUS.md) records verified evidence and remaining work. [Security](SECURITY.md) and [the threat model](docs/THREAT_MODEL.md) state the trust boundaries. [Roadmap](docs/ROADMAP.md) separates this POC from future research.

Licensed under [Apache-2.0](LICENSE).
