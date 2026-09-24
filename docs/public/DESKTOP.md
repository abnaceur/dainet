# Linux desktop candidate

## Local Web AI — public-testing candidate

Use AI now includes **Open Web AI**, which opens a responsive browser workspace
for the installed node. The page lists signed stored model metadata, displays
live peer/compute/credit state, streams responses, shows elapsed execution time,
supports cancellation, and reviews the privacy and maximum provisional-credit
exposure before community or automatic execution. It has no cloud account,
analytics, external fonts, scripts, CDN, or hosted runtime. The browser talks
only to the node's authenticated loopback gateway; inference remains local or
peer-to-peer.

Assistant responses render complete and still-streaming Markdown fences as
scrollable code blocks with a language label and Copy control. A response that
reaches its token limit before writing the closing fence still displays the
received code. This intentionally is not a general Markdown/HTML renderer:
generated prose and code are inserted only as text, so model-produced markup or
scripts cannot execute in the page.

Web AI defaults to a 64-token response and permits an explicit 1–128 token total.
The validated execution and accounting limit remains 32 tokens per job. If a
model reaches that per-job limit, the page automatically continues with the
original prompt and response-so-far, using at most four bounded jobs. Progress
identifies the continuation number, cancellation stops subsequent jobs, and the
status says when the total response limit was reached. Automatic/community
review shows the maximum job count and total charge before anything is sent.

The current installable package containing these corrections is
`dist/dainet_0.2.0~public9_amd64.deb`; its review bundle is
`dist/dainet-linux-amd64-0.2.0-public9-candidate.tar.gz`. These are signed with
the documented development key and remain public-testing candidates, not an
accepted production release.

The packaged default enables that gateway on `127.0.0.1:8123`. Upgrades preserve
the operator's existing conffile, so older installations must add a loopback
`[gateway]` section before this button can open the page. Do not proxy or forward
the browser/API port. Public peer ingress uses the authenticated libp2p ports and
is unrelated to this loopback UI.

The launch URL transfers the node's bearer token in a fragment and the page
removes it immediately, never persists it, and applies a restrictive content
security policy. A browser extension running in the chosen local profile can
still observe page data and act with that session's node authority. Use a trusted
browser profile and close the tab on a shared desktop.

## Public1 source candidate — controlled local verification

The current source adds proof-bound public funding review/confirmation without
making the GUI an accounting authority. A finalized profile-bound account view is
required before the funding action enables. The review shows exact reserved role
caps, the signed maximum-debit ceiling, verification level and prompt/transcript
disclosure; confirmation is revalidated by the daemon against fresh proofs before
signing.

The `0.2.0~public1` desktop/operator package passed clean Ubuntu 22.04, Ubuntu
24.04 and Debian 12 KVM systemd lifecycles. Each installed GTK test generated and
pinned an invited-testnet profile with unavailable witnesses, then verified the
public-candidate warning, unavailable balance and disabled funding action. A deep
Ubuntu 24.04 run on the exact rebuilt package passed the trained CPU runtime and
controlled signed funded-reference workflow. These tests do not provide a
deployable network profile, successful new-path public funding, independent
operators, production signing or public acceptance. The older immutable desktop
bundle notes below remain historical records.

## Tray increment (verified desktop12 candidate)

Current bundle: `dist/dainet-linux-amd64-0.2.0-desktop12-candidate.tar.gz`.
Extract it, follow `INSTALL.txt`, and launch DAInet from the application menu.
This is a private-network candidate using a disposable development verification
key. It does not configure or deploy a public network.

The manager now exports Open, Pause/Resume and Quit actions through the desktop
indicator. The package uses the distribution's GTK3 Ayatana/AppIndicator binding;
source execution still opens normally if no indicator library is available.
Settings reports whether an indicator watcher has connected. With that connection,
Keep running hides the window and preserves access through the tray. Without it,
the manager exits and the application launcher remains the reopening path. Losing
the watcher while hidden reopens the window. No action enables sharing implicitly.

Tray state expires after 30 seconds without a successful authenticated snapshot;
stale or busy state disables Pause/Resume. There is no background polling of the
privileged helper. An explicit tray action opens the manager, reads current node
state, requests the selected state and verifies the result. It does not toggle
based solely on stale UI data. Quit follows the configured close/confirmation
policy and exits the manager. Window-started inference and model downloads cancel
on close; separately authorized runtime installation can still continue.

Actual GTK menus and live-node pause/resume passed locally, including stale-action
rejection, and the current session's actual watcher exercised hide/reopen. These
are not human panel/password-dialog/accessibility acceptance. The supported OS
package gates and broader desktop acceptance remain separately recorded in the
status ledger. The GTK3 compatibility dependency is available in the supported
[Ubuntu 22.04](https://packages.ubuntu.com/jammy/gir1.2-ayatanaappindicator3-0.1),
[Ubuntu 24.04](https://packages.ubuntu.com/noble/gir1.2-ayatanaappindicator3-0.1) and
[Debian 12](https://packages.debian.org/bookworm/gir1.2-ayatanaappindicator3-0.1)
repositories. Its [upstream connection signal](https://github.com/AyatanaIndicators/libayatana-appindicator/blob/master/src/app-indicator.c)
reports watcher registration/loss; it is not a guarantee that a particular panel
theme displays the icon. Upstream favors its newer GLib library for new toolkit
integrations; this narrow adapter serves the existing GTK3 Linux baseline.

Desktop12 passed the required source workflow and installed package/GTK tests on
Ubuntu 22.04/24.04 and Debian 12. Installed indicator loading, pause/resume and
stale-action rejection passed on all three. Ubuntu 24.04 also passed actual
trained-model activation/inference, cancellation recovery and runtime restart
checks. The full [evidence ledger](../PUBLIC_IMPLEMENTATION_STATUS.md) distinguishes
these controlled checks from human panel/accessibility/authorization acceptance.
The previous verified bundle below remains available unchanged.

## Previous verified desktop11 bundle

Desktop11 adds selectable Activity and Peers views. Activity
shows job IDs, roles, actual state and recorded provisional units, and can cancel
unfinished jobs after confirmation. Peers shows current ban/connectivity and
announcement state with reviewed local ban/unban controls. Failed refreshes
disable actions; state is checked again after confirmation. These controls do
not provide public joining, final credit settlement or network-wide moderation.
The broker allows a bounded three-second handoff after cancellation while keeping
the old worker's capacity occupied throughout cleanup. Immediate subsequent
inference passed in the installed runtime test. Previous archives, including
desktop9, are preserved unchanged.

The current local bundle is
`dist/dainet-linux-amd64-0.2.0-desktop11-candidate.tar.gz`. Extract it and follow
`INSTALL.txt`, then launch DAInet from the Linux application menu as your normal
user. The bundle uses a development verification key and remains a private-node
candidate. It does not join an operational public network.

Desktop11 passed installed GTK and package lifecycle checks on Ubuntu 22.04/24.04
and Debian 12. The Ubuntu 24.04 runtime gate exercised the actual installed GUI,
Polkit-authorized model activation, trained CPU inference/streaming, owner limits
Activity cancellation and broker-crash recovery. A scoped VM policy authorized the test user; it does
not stand in for human password-dialog usability review. The private four-host
pipeline, earning/spending, repair and dispute workflow also passed.
[Status and evidence](../PUBLIC_IMPLEMENTATION_STATUS.md) record exact source and
package versions and the retained failed attempts.

To use the starter model: install the CPU runtime in Setup, enable local execution
and assign at least 2 GiB RAM in Resources, then download/verify and activate the
starter in Models. Select its new content root in Use AI. The model has a 512-token
context and a 32-token output cap; it supports local CPU execution only. Local
activation grants no network admission or public credits.

## Contribution and credit inspection increment

Credits now separates available/reserved private credit, private service receipts,
private-policy grants and spending. The latest 32 account records identify
included, disputed and superseded evidence; totals use the full journal. Public
credit and a sponsored introductory allowance remain explicitly unavailable or
unconfigured. A resource allocation does not create a startup balance. The
confirmed public economic rules are in [CREDIT_POLICY.md](CREDIT_POLICY.md).

Community and automatic inference display the exact selected model, mode, output
limit and maximum private credit budget before submission, together with the
current verification and privacy limitations. Cancel starts no job. The daemon
continues to enforce the budget; this dialog does not turn private reservations
into globally final authorizations. Failed account refreshes mark displayed
history stale. This increment requires matching daemon/CLI management support;
it is not part of the immutable desktop4 artifact documented below.

For a configured public candidate, Credits now displays only a fresh
profile-bound finalized balance and enables “Review public funding request”. The
user selects a bounded unsigned funding protobuf; the unprivileged app reads it
and passes only encoded bytes through the allowlisted helper. Before confirmation,
the dialog shows maximum debit, exact reserved amount, every funded role charge,
the independent review/adjudication level and the fact that provider and funded
committee operators receive the prompt/transcript. Cancel signs or submits
nothing. The confirmed intent and debit are revalidated immediately before the
daemon's existing proof-bound funding signer runs. Included is shown separately
from proof-finalized. No desktop display or preview is spend authority.

This is a native GTK 3 node manager under development. It is not a public-network release. The accepted POC bundle remains unchanged.

For an isolated developer node, use `python3 desktop/app.py --config /absolute/user-node/config.toml --cli /absolute/checkout/target/debug/dainet`. The owner starts that daemon separately. The app uses real daemon state and has no synthetic peers, balances or example activity.

A candidate built with `python3 scripts/build-deb.py --version '0.2.0~desktop2' --desktop` includes a desktop launcher, GTK dependencies and a Polkit helper. The matching binaries must first be built; existing M10 binaries lack management commands. A normal launch uses `dainet-desktop` and authenticates system administration through the Linux authorization dialog. The GUI stays unprivileged. Closing asks whether to leave the node running or pause it first. Settings can remember this choice separately for each node and Linux user. Pause is verified before the window exits; failure leaves the window open. Active requests started in this window are cancelled on close. Pause is a live state and does not survive a daemon restart. Tray controls and complete onboarding remain incomplete.

Verified so far: actual unprivileged GTK window, real daemon snapshots, pause/resume, cancel resource preview, confirmed atomic resource update, pending-restart display and rejection of unsafe helper operations. The candidate package passed lifecycle tests on Ubuntu 22.04/24.04 and Debian 12; this does not complete the production desktop gate. See PUBLIC_IMPLEMENTATION_STATUS.md.

Models now offers signed metadata inspection, verified local chunk counts, pinning and confirmation before unpinning. Pinning is a storage preference, not admission; metadata and hardware requirements are declarations. Activity, peers and credits expose bounded inspection views. The Use AI page now selects real stored roots, enforces a budget/token limit, streams actual output and supports cancellation. Its installed VM gate passed actual streamed CPU inference and cancellation of the worker on disconnect. Public catalog browsing, useful-model onboarding, network joining/profile import, GPU allocation, tray integration and verified updates remain open. No public network endpoint is fabricated.

The app saves only its close preference in a private file under `$XDG_CONFIG_HOME/dainet-desktop` (normally `~/.config/dainet-desktop`). Invalid or unsafe preference files fall back to asking. System package removal preserves these per-user preferences. No privileged helper can select this path or edit it.

Desktop2 source passed actual GTK/daemon tests for model integrity inspection, pin/garbage-collection protection, close cancellation, remembered preferences and unavailable-daemon failure. The helper drains subprocess output with explicit memory and elapsed-time limits. Desktop2 passed fresh install/upgrade/uninstall/purge and actual installed unprivileged GTK pause/close tests on Ubuntu 22.04/24.04 and Debian 12. The runtime VM also passed actual streamed inference and worker cancellation. Positive graphical system authorization and complete onboarding remain open; see PUBLIC_IMPLEMENTATION_STATUS.md.

Install the reviewable desktop2 bundle by extracting `dist/dainet-linux-amd64-0.2.0-desktop2-candidate.tar.gz` and following its `INSTALL.txt`. The bundle uses a development verification key and has no public network profile.

## Runtime setup — desktop4 candidate

Setup can inspect the fixed CPU reference profile, display disk requirements and pinned dependencies, and open packaged dependency-license notices. Review and install requires a separate Polkit authorization from ordinary node management. No path, wheel source, shell command or GPU profile can be supplied through that operation. The confirmed plan is bound to the packaged lock digest and is rejected after a package change.

Installation runs in a fixed transient systemd service with a 30-minute execution limit. The app reports actual phases, service failure and retry state; closing it does not interrupt package installation. Duplicate requests do not create a second installer. A shared installation lock also excludes the manual runtime installer. CPU setup refuses a configured GPU runtime. The installer snapshots its verified lock, rechecks the packaged lock/GPU policy before activation, and writes completion atomically after actual import verification. Incomplete completion markers are repaired by revalidation. Upgrading/removing the node is rejected while this setup service is active.

Exact dependency download size and byte-level progress are not yet cataloged; the app explicitly says so and reports the 3 GiB free-disk requirement separately. Notices were extracted from hash-verified pinned CPython 3.12 Linux CPU wheels; other binary profiles still need their license review. The desktop4 installed service passed setup failure/retry, duplicate exclusion, disconnect continuity, incomplete-marker repair and actual unprivileged worker inference in Ubuntu 24.04. All three baseline distributions passed installed GTK and package lifecycle checks. These checks do not complete useful-model onboarding, public joining, positive graphical system authorization, or the P05 production gate.

The latest runtime-setup bundle is `dist/dainet-linux-amd64-0.2.0-desktop4-candidate.tar.gz`. Extract it and follow `INSTALL.txt`; use Setup in the app for the fixed CPU profile. Runtime imports are checked as the restricted worker account, with readable runtime files and private installation locks/markers.


## Trained local starter model — desktop9

The Models page now supports the pinned SmolLM2 CPU starter model through a
verified download and separate local activation. See [model onboarding](MODEL_CATALOG_PLAN.md)
for exact size, RAM/context bounds and privacy/admission limits. The owner must
enable local CPU execution with at least 2 GiB RAM before activation. Existing
resource limits, sharing state and registry authority are preserved. The desktop9 installed and
actual-runtime gates passed; the earlier desktop6 bundle does not contain this
adapter. Public model admission, GPU validation and public network onboarding
remain incomplete.

### Resource inspection and exact edits

Resources now provides a scrollable, keyboard-focusable editor for UTC daily
sharing intervals, minimum free disk, output limits and the existing CPU/RAM/
storage/bandwidth controls. Review lists actual changes before restart. Unchanged
byte values are preserved exactly even when their displayed GiB/MiB values round;
external GPU configuration is also preserved. Stale revisions and failed refreshes
require a new snapshot before saving. The schedule controls work admission;
already accepted jobs retain their bounded duration.

Inspect hardware reports CPU/RAM/battery observations and bounded NVIDIA device
inventory, including stable UUID, driver and observed total/free VRAM. Inspection
does not reserve memory or authorize a GPU workload. Per-device GPU allocation
remains unavailable until runtime isolation and catalog compatibility are verified.
The existing local SmolLM2 starter still runs on CPU. Labels expose accessible
names and keyboard focus; the real-daemon GTK test exercises review, cancellation,
exact-value preservation, restart semantics and stale edits. Human screen-reader,
Polkit-dialog and complete public-onboarding acceptance remain open.

## Accessibility infrastructure in minimal installations

The next desktop candidate explicitly depends on `at-spi2-core`. GTK recommends
this package, but clean hosts installed without recommended packages otherwise
lack the accessibility bus and emit an `org.a11y.Bus` warning. The installed-GTK
test now requires an actual unprivileged session-bus address before exercising
the window. This checks the infrastructure, not screen-reader usability or full
keyboard accessibility. Baseline package validation passes for desktop16;
previous candidate archives remain unchanged.


Inference keyboard access (source after Desktop18): Alt+M selects the model,
Alt+E selects execution mode, Alt+C selects the maximum credit field, Alt+T selects
output tokens, Alt+P focuses the prompt, Alt+R runs the model and Alt+Q cancels an
active request. Tab leaves the prompt; Enter inserts a newline. Controls remain
subject to existing enabled/disabled and confirmation rules. Automated accessible
name/focus checks do not replace a human screen-reader assessment.
