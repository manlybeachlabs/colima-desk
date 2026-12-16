<!-- For editors: every claim here comes from docs/spec-*.md or the code; change the spec first, then this page. The pictures in
     docs/images are window-only captures of the app (version 0.3) on Linux, running over the repository's fake tools (Scripts/fake,
     a private HOME) at 1280x800: never a real machine. The Mac pictures are taken by the release coordinator on a Mac and replace or
     join these before the release. Scripts/gate.sh --checks checks the links and the brand rules. This page is for people who have
     never heard of the app: developer material lives in docs/development.md and CONTRIBUTING.md.
     The sections "What is Colima?" and "Replace Docker Desktop or OrbStack" also state facts about Colima, Docker Desktop and OrbStack:
     each comes from that project's own pages, linked in the text, as read in December 2026. Recheck those pages before changing them. -->

<p align="center">
  <img src="docs/images/app-icon.png" width="128" height="128" alt="The Colima Desk icon">
</p>

<h1 align="center">Colima Desk</h1>

<p align="center"><b>Containers and Kubernetes, without Docker Desktop. On the Mac and on Linux.</b></p>

<p align="center">
  Your Colima machines, the Docker engines you already have, remote Docker hosts and Kubernetes clusters in one calm window.<br>
  It drives the same <code>colima</code>, Docker Engine and <code>kubectl</code> you already use, so nothing is hidden and nothing is locked in.
</p>

<p align="center">
  <a href="https://github.com/manlybeachlabs/colima-desk/releases/latest"><img src="https://img.shields.io/badge/Download-Mac_and_Linux-0E7C66?style=for-the-badge" alt="Download Colima Desk for Mac and Linux (free)" height="44"></a>
</p>

<p align="center">
  <b>Free and open source (MIT). No account, no telemetry.</b><br>
  <sub>macOS 26 or later on Apple silicon · Linux x86_64 (.deb, .rpm, AppImage) · <a href="https://github.com/manlybeachlabs/colima-desk/releases/latest">Release notes</a></sub>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-0.3.0-0E7C66" alt="Version 0.3.0">
  <img src="https://img.shields.io/badge/macOS-26%2B-blue" alt="macOS 26 or later">
  <img src="https://img.shields.io/badge/Linux-x86__64-blue" alt="Linux x86_64">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license"></a>
</p>

<p align="center">
  <img src="docs/images/containers-light.png" width="860" alt="The Colima Desk window on the Containers page: the sidebar with the connection's pages, containers grouped by Compose project with a running count, and the details of the selected container">
  <br>
  <sub>The Containers page. Every picture on this page shows the app over test tools, not a real machine.</sub>
</p>

<p align="center">
  <a href="#what-is-colima">What is Colima?</a> ·
  <a href="#what-you-get">What you get</a> ·
  <a href="#replace-docker-desktop-or-orbstack">Replace Docker Desktop or OrbStack</a> ·
  <a href="#switching-in-5-minutes">Switching in 5 minutes</a> ·
  <a href="#works-with-what-you-already-use">Works with what you already use</a> ·
  <a href="#install">Install</a> ·
  <a href="#updates">Updates</a> ·
  <a href="#privacy">Privacy</a> ·
  <a href="#logs-and-bug-reports">Logs</a> ·
  <a href="#faq">FAQ</a>
</p>

## What is Colima?

[Colima](https://github.com/abiosoft/colima) describes itself as *container runtimes on macOS (and Linux) with minimal setup*. If you
know Docker, think of it as the part that makes `docker` work: Colima starts a small Linux virtual machine and runs Docker Engine (or
containerd) inside it, and your `docker` and `docker compose` commands talk to that engine.

- **Built on Lima.** The name means *Containers on Lima*: Colima uses [Lima](https://github.com/lima-vm/lima) to create and run the
  virtual machine.
- **Your choice of engine for the machine.** On a Mac: Apple Virtualization (`vz`), with Rosetta for Intel (amd64) images;
  [Krunkit](https://github.com/libkrun/krunkit) on Apple silicon; or QEMU. On Linux: QEMU with KVM.
- **Kubernetes when you want it.** `colima start --kubernetes` adds a [k3s](https://github.com/k3s-io/k3s) cluster to the machine.
- **Several machines.** Each Colima *profile* is its own machine, with its own CPUs, memory, disk and Docker engine (`colima start work`).
- **Free and open source.** Colima is released under the MIT license.

Colima itself is a command line tool. **Colima Desk is the app on top of it**, and it also opens the other Docker engines, remote hosts
and clusters you work with, so you have one window for all of them.

## What you get

### One place for every engine: the Connection Manager

Colima Desk opens on the **Connection Manager**. It lists what you work with, grouped as *This computer* and *Remote*, and finds the
engines already on this computer for you to add:

- **Colima on this computer**: every Colima machine, in one connection.
- **An engine you already have**: Docker Engine, rootless Docker, Podman, Docker Desktop, OrbStack, Rancher Desktop or any other Docker
  engine with a local socket or Docker context. Finding them only looks; it never starts anything.
- **A remote host**: Docker over SSH (pick hosts from your `~/.ssh/config` or type `user@host`), or over TLS and TCP (import your
  Docker contexts and add the certificates).
- **A Kubernetes cluster**: any context of a kubeconfig file; an expired sign-in has a **Sign in** button.

Each connection opens in a window of its own, so production and your laptop never share a screen by accident. Untick *Show this window
at startup* and the app opens straight on the connection you used last.

<p align="center">
  <img src="docs/images/manager-light.png" width="760" alt="The Connection Manager: the actions Run Colima on this computer, Use an engine you already have and Connect to a remote host, and the list of connections with engines found on this computer">
</p>

### An overview first

Each connection opens on **Overview**: what runs, how many containers, images and volumes, and what needs you. If Docker Desktop or
OrbStack still holds containers, images or volumes, a card offers to copy them over.

<p align="center">
  <img src="docs/images/overview-light.png" width="760" alt="The Overview page of a Colima connection: the machine's state and the counts of containers, images and volumes">
</p>

### Machines without the flags

Create a Colima machine from a sheet instead of a command line: CPUs, memory, disk, engine and Kubernetes. Start, stop, restart or edit
it and watch Colima's own progress, with a download bar and Cancel. Each machine shows its state, its resources and its address to copy,
a terminal inside it, and deleting one keeps its data unless you say otherwise.

<p align="center">
  <img src="docs/images/machines-light.png" width="760" alt="The Machines page: the machines with their state and engine, and the details of the selected machine">
</p>

### Containers and Compose projects, sorted for you

Containers are grouped by Compose project, with a running count per project. What is running comes first; stopped containers fold
away at the end. Start, stop, restart or delete a container or a whole project, open a published port in your browser, or start a new
container from a sheet. Each container has **Info, Stats, Logs, Terminal and Files** tabs.

### Logs you can actually read

Follow a container's logs live, pause, search, show timestamps, see stderr in red and ANSI colours as intended, then copy or save them.

<p align="center">
  <img src="docs/images/logs-light.png" width="760" alt="The Logs tab of a container: timestamped lines, the search field and the follow, timestamps, pause, copy and save buttons">
</p>

### Kubernetes, beside your containers

Turn k3s on for a Colima machine, or connect any cluster from your kubeconfig. Browse pods and services, follow a pod's logs, open a
shell in it, and open a service in your browser through a port forward the app starts and reuses.

### See what uses your computer

The **Activity Monitor** shows every machine and its running containers with CPU, memory, network and disk figures that refresh every
second, and Stop on the selected row.

<p align="center">
  <img src="docs/images/monitor-light.png" width="760" alt="The Activity Monitor: the machine with its running containers indented under it, each with CPU, memory, network and disk figures">
</p>

### Images, volumes and networks

Pull images with Docker Hub search and a tag picker, see which containers use each image, and prune what you no longer need. Create,
import, browse and clean up volumes; create, inspect and delete networks. Built-in networks and anything still in use are protected.

<p align="center">
  <img src="docs/images/images-light.png" width="760" alt="The Images page: images with their tags and sizes, and the details of the selected image">
</p>

### docker commands follow the engine you choose

Pick an engine with **Use for docker commands**, and `docker` and `docker compose` in your terminal talk to it. Looking at another
connection in the app never switches your context behind your back. The **Commands** page has the lines to copy, including a
`DOCKER_HOST` line for tools that skip Docker contexts.

<p align="center">
  <img src="docs/images/commands-light.png" width="760" alt="The Commands page: the lines to copy for docker, docker compose and DOCKER_HOST">
</p>

### Always within reach

On the Mac a small llama in the menu bar, on Linux an icon in the system tray: it shows whether Colima is running, and lists your
machines to start or stop without opening a window.

<p align="center">
  <img src="docs/images/containers-dark.png" width="760" alt="The Containers page in dark mode">
  <br>
  <sub>Light or dark, it follows your system.</sub>
</p>

## Replace Docker Desktop or OrbStack

**Who it is for:** you use `docker` and `docker compose` every day, on a Mac or a Linux desktop, and you want a free, open-source setup
you can use at work without a licence to track.

**What you keep**

- The same `docker` and `docker compose` command line, talking to a real Docker Engine. Your Dockerfiles and Compose files stay as they
  are.
- Images, volumes and networks, with a window to browse and clean them up.
- A local Kubernetes cluster (k3s) when you need one, and the clusters you already use.
- Your scripts and habits: anything that runs `docker` today keeps running it.

**What changes**

- The engine underneath is Colima, which on its own is a command line tool. Colima Desk gives it the window.
- Machines are explicit: you choose CPUs, memory and disk per machine, and you can keep several.
- `docker` follows the engine you pick with **Use for docker commands** (a Docker context such as `colima` or `colima-<name>`).

**What it costs:** nothing. Colima and Colima Desk are both free and MIT-licensed, for personal and commercial use alike.

### Side by side

As of December 2026, from each product's own pages (linked under the table). A dash means we did not find it stated there, not that the
feature is missing.

| | Colima Desk + Colima | Docker Desktop | OrbStack |
|---|---|---|---|
| Price for work use | Free, any use | Free for personal use, education, non-commercial open source and small businesses (fewer than 250 employees and less than $10 million annual revenue); a paid subscription for professional use in larger organizations | Free for personal, non-commercial use; business and commercial use need a licence ($8 per user per month on its pricing page) |
| Licence | Open source (MIT) | Docker Subscription Service Agreement (built with open-source components) | Closed source (some components open source) |
| `docker` CLI and Compose | Yes, a real Docker Engine | Yes, included | Yes, an unmodified Docker Engine |
| Kubernetes | Yes (k3s through Colima, or any cluster you connect) | Yes (kubeadm or kind) | Yes (single-node cluster) |
| Account to use the app | No | Not required by default (an organization can enforce sign-in) | – |
| Usage data sent by the app | None | "Send usage statistics", on by default, can be turned off | Collects usage data, per its privacy policy |
| Platforms | macOS 26+ on Apple silicon; Linux x86_64 | Mac, Windows and Linux | macOS 14+ |

What the others offer that Colima Desk does not:

- **Docker Desktop** runs on Windows too, and has [Docker Extensions](https://docs.docker.com/extensions/) for third-party tools inside
  the app.
- **OrbStack** runs [full Linux machines](https://docs.orbstack.dev/machines/) of many distributions, gives containers
  [automatic domain names](https://docs.orbstack.dev/docker/domains) such as `container-name.orb.local`, and supports Intel Macs and
  macOS 14 or later.

If those matter to you, they are good tools. If what you want is Docker and Kubernetes in a free, open-source app, Colima Desk is for
you.

Sources: Docker Desktop's [licence terms](https://docs.docker.com/subscription/desktop-license/),
[pricing](https://www.docker.com/pricing/), [overview](https://docs.docker.com/desktop/),
[Kubernetes](https://docs.docker.com/desktop/features/kubernetes/) and
[settings](https://docs.docker.com/desktop/settings-and-maintenance/settings/); OrbStack's [pricing](https://orbstack.dev/pricing),
[FAQ](https://docs.orbstack.dev/faq), [terms](https://docs.orbstack.dev/legal/terms),
[privacy policy](https://docs.orbstack.dev/legal/privacy) and [Kubernetes](https://docs.orbstack.dev/kubernetes/); Colima's
[README](https://github.com/abiosoft/colima). Prices and terms change: check those pages before you decide.

## Switching in 5 minutes

1. **Install Colima Desk** (see [Install](#install)). When Colima is not installed, the app says so and offers to install it: with
   Homebrew on a Mac that has it, otherwise Colima's and Lima's own release files (checked against their SHA-256 sums) into
   `~/.local`, plus QEMU from your Linux distribution's packages. Nothing is installed until you press the button.
2. **Create a machine** in one click (or from the sheet, with the CPUs, memory and disk you want) and start it.
3. **Coming from Docker Desktop or OrbStack?** Keep it running and choose **Review and copy…** on the Overview card (on the Mac also
   **File > Migrate from Docker Desktop…**). It copies:
   - **images**, with their tags and platforms;
   - **volumes**, with their data and labels;
   - **containers**, re-created stopped with their image, command, environment, ports, restart policy, labels (so Compose projects
     group again), mounts and networks.

   The old app is only read: its images, volumes and containers stay as they are. Names already on the machine are skipped, and the
   sheet checks the free disk space first.
4. **Point `docker` at the new machine** with **Use for docker commands**. It switches your Docker context (`colima` for the default
   machine, `colima-<name>` for the others); `docker context ls` shows them all.
5. **Quit the old app** and run `docker ps` or `docker compose up` as usual. To go back, the old app's context is still there:
   `docker context use desktop-linux` is Docker Desktop's.

## Works with what you already use

Colima Desk adds no runtime and no daemon of its own. It is a window onto the tools you already use:

- **Your machines are Colima profiles.** Machines you already have show up as they are, and a machine you create in the app is a normal
  Colima profile you can use from the terminal. Starting a machine from the app does not rewrite its `colima.yaml`.
- **Your containers are Docker Engine containers.** The app talks to each engine's own Docker socket (or over SSH or TLS to a remote
  one), so `docker ps` and the app agree.
- **Your clusters are your kubeconfig.** The Kubernetes pages use `kubectl` with your contexts.
- **Nothing to undo.** Everything the app does is something you could have typed yourself. Stop using it and your machines, images and
  volumes are exactly where they were.

## Install

### Mac

1. **Download** Colima Desk for Mac from [Releases](https://github.com/manlybeachlabs/colima-desk/releases/latest), open the disk
   image and drag **Colima Desk** to Applications.
2. **Open it.** If Colima is missing, the app offers to install it. Prefer to do it yourself? `brew install colima docker`.

Requirements: macOS 26 or later on a Mac with Apple silicon. Colima Desk is built and tested with Colima 0.10.

Coming from Colima Desk 0.2 (the earlier Mac-only app)? It updates itself to 0.3 once; your machines and containers stay as they are,
and your automatic-update choices carry over. Other choices in Settings start from their defaults, so look them over once.

### Linux

Download the package for your system from [Releases](https://github.com/manlybeachlabs/colima-desk/releases/latest) (x86_64), check it
against `SHA256SUMS`, and install it:

```bash
# Debian 12+, Ubuntu 22.04+
sudo apt install ./colima-desk_0.3.0_amd64.deb
# Fedora 38+ and other rpm systems
sudo dnf install ./colima-desk-0.3.0-1.x86_64.rpm
# Any other distribution: the AppImage, no install needed
chmod +x Colima-Desk-0.3.0-x86_64.AppImage && ./Colima-Desk-0.3.0-x86_64.AppImage
```

Then open **Colima Desk** from your applications menu (or run `colima-desk`).

Requirements: a Wayland or X11 desktop with Vulkan graphics (Mesa's drivers are enough), `openssh-client` for remote hosts, and, for
Colima machines, KVM (your user in the `kvm` group). The tray icon needs a desktop with a system tray (on GNOME, the AppIndicator
extension); without one, closing the window asks before it quits. To use the system's Docker Engine directly, your user must be in the
`docker` group; the app shows the two commands when it is not.

## Updates

On the Mac, and on Linux with the AppImage, Colima Desk checks for a new version once a day, downloads it in the background and installs
it when you quit; **Check for Updates…** (Settings, the tray or menu bar menu, and on the Mac the app menu) checks right away. The update
feed is signed and checked before anything is installed, so a changed or foreign update is refused. You can turn automatic checks and
downloads off in Settings > General.

The .deb and .rpm packages do not update themselves: install the newer package from Releases the same way.

## Privacy

- **No telemetry, no analytics, no account.** Colima Desk has no server of its own.
- **What it runs on your computer:** `colima`, `kubectl` with your contexts, `ssh` to the hosts you added, a few version checks to see
  which tools you have, and installers only when you press Install. Docker calls go straight to each engine's socket, or through SSH
  or TLS to the remote hosts you added.
- **What it sends over the network, and when:**
  - the update check, once a day and when you press Check for Updates: a plain download of the release list from
    `github.com/manlybeachlabs/colima-desk/releases` (only the app's version goes with it, in the User-Agent);
  - Docker Hub search and tag lookups (`hub.docker.com`), only while you type in the Pull Image sheet;
  - on the first-run and Install Colima pages, a request to `github.com/abiosoft/colima/releases/latest` and
    `github.com/lima-vm/lima/releases/latest` to see whether you are online and which version is current; when you press Install,
    the downloads of Colima, Lima and the docker command line from their GitHub and `download.docker.com` release pages.

  Image pulls are made by your Docker Engine, not by the app. No system profile is sent.
- **What it writes:** its settings, saved connections (`connections.json`, never a password or key), the update settings and a list of
  actions on remote hosts (`activity.jsonl`, the newest 1000) in `~/.config/colima-desk` (or `$XDG_CONFIG_HOME/colima-desk`); its log
  ([below](#logs-and-bug-reports)); docker's current context in `~/.docker/config.json` when you choose **Use for docker commands**; on
  Linux, `~/.config/autostart/colima-desk.desktop` when you turn on Start at login, and passphrases you choose to save in your desktop's
  keyring (Secret Service).
- **It asks before anything destructive:** deleting a machine (its data kept by default), removing containers, images, volumes and
  networks, and every prune.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Logs and bug reports

Colima Desk keeps one log file, `colima-desk.log`: a line when the app starts and when a background job ends or fails, and, if the app
ever crashes, the crash message with its backtrace. It never holds a password or key.

| System | Folder |
|---|---|
| Mac | `~/Library/Logs/Colima Desk` |
| Linux | `~/.config/colima-desk/logs` (or `$XDG_CONFIG_HOME/colima-desk/logs`) |

**Settings > General > Troubleshooting > Show Logs** opens the folder on every system (on the Mac also **Help > Show Logs**). When you
[report a bug](https://github.com/manlybeachlabs/colima-desk/issues), attach the file and say what you did; About has **Copy version
info** for the versions.

## FAQ

<details>
<summary><b>Do I still need Colima?</b></summary>

For local machines, yes: Colima Desk runs the `colima` you have, and can install it for you. For other engines, remote hosts and
clusters, no: the app talks to them directly.
</details>

<details>
<summary><b>Will it change my existing machines or their <code>colima.yaml</code>?</b></summary>

No. Your machines show up as they are. Starting or restarting a machine from the app leaves its `colima.yaml` alone; only Create and Edit
save settings, because that is the change you asked for.
</details>

<details>
<summary><b>Which engine does <code>docker</code> in my terminal use?</b></summary>

The one you choose with **Use for docker commands**; the app never switches it on its own.
</details>

<details>
<summary><b>Is Colima Desk free for work?</b></summary>

Yes. Colima Desk and Colima are both free and open source under the MIT license, for personal and commercial use, in a company of any
size. There is no paid tier, no licence key and no account.
</details>

<details>
<summary><b>Can I go back to Docker Desktop or OrbStack?</b></summary>

Yes. Colima Desk does not remove or change the other apps: copying from them only reads them. Point `docker` back with
`docker context use` (`docker context ls` lists the contexts). Your Colima machines stay where they are until you delete them.
</details>

<details>
<summary><b>Does it run on Intel Macs, older macOS, Windows or ARM Linux?</b></summary>

Not yet. Colima Desk 0.3 needs macOS 26 or later on Apple silicon, or Linux on x86_64.
</details>

<details>
<summary><b>Does it collect any data?</b></summary>

No. There is no telemetry, no analytics and no account. See [Privacy](#privacy) for every network call it makes.
</details>

## Contributing

Colima Desk is open source and contributions are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md); how the app is built, tested
and put together is in [docs/development.md](docs/development.md).

## Community

Questions and ideas: [GitHub Discussions](https://github.com/manlybeachlabs/colima-desk/discussions).

## License

Colima Desk is released under the [MIT license](LICENSE). The third-party software it includes (Rust crates, the Inter and JetBrains
Mono fonts, Lucide icons) and their licences are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), which ships with every
package.

Colima Desk is an independent project, not affiliated with or endorsed by the Colima project, Docker, Inc. or OrbStack. Docker and
Docker Desktop are trademarks of Docker, Inc.; OrbStack is a trademark of its owner; Kubernetes is a trademark of The Linux Foundation.
Other names belong to their owners.

## Made by Manly Beach Labs

Colima Desk is a free app from [Manly Beach Labs](https://manlybeachlabs.com/?utm_source=colima-desk&utm_medium=github&utm_campaign=readme&utm_content=website):
independent apps. Good software. Better living. Follow
[@manlybeachlabs on X](https://x.com/manlybeachlabs?utm_source=colima-desk&utm_medium=github&utm_campaign=readme&utm_content=x).
