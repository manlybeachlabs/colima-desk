<!-- For editors: every claim here comes from docs/spec-*.md or the code; change the spec first, then this page. The pictures in
     docs/images are captures of the app (version 0.3) on a Mac, running over the repository's fake worlds (a private HOME) at
     1280x800, never a real machine or a real cluster, placed on macOS wallpapers with a caption: Scripts/shots (take-mac.sh on a Mac,
     then compose-all.sh) makes them all, light and dark. Scripts/gate.sh --checks checks the links and the brand rules.
     This page is for people who have never heard of the app: developer material lives in docs/development.md and CONTRIBUTING.md.
     The sections "What is Colima?" and "Replace Docker Desktop or OrbStack" also state facts about Colima, Docker Desktop and OrbStack:
     each comes from that project's own pages, linked in the text, as read in December 2026. Recheck those pages before changing them. -->

<p align="center">
  <img src="docs/images/app-icon.png" width="128" height="128" alt="The Colima Desk icon">
</p>

<h1 align="center">Colima Desk</h1>

<p align="center"><b>Docker and Kubernetes, local and remote, in one desktop app. On the Mac and on Linux.</b></p>

<p align="center">
  Your Colima machines, the Docker engines already on your computer, Docker hosts over SSH and every Kubernetes cluster in your
  kubeconfig, in one calm window.<br>
  It drives the same <code>colima</code>, Docker Engine and <code>kubectl</code> you already use, so nothing is hidden and nothing is locked in.
</p>

<p align="center">
  <a href="https://github.com/manlybeachlabs/colima-desk/releases/latest"><img src="https://img.shields.io/badge/Download-Mac_and_Linux-0E7C66?style=for-the-badge" alt="Download Colima Desk for Mac and Linux (free)" height="44"></a>
</p>

<p align="center">
  <b>Free and open source (MIT). No account, no telemetry.</b><br>
  <sub>macOS 14 or later on Apple silicon · Ubuntu 22.04+, Debian 12+, Fedora 38+ and other Linux on x86_64 (.deb, .rpm, AppImage) · <a href="https://github.com/manlybeachlabs/colima-desk/releases/latest">Release notes</a></sub>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-0.3.1-0E7C66" alt="Version 0.3.1">
  <img src="https://img.shields.io/badge/macOS-14%2B-blue" alt="macOS 14 or later">
  <img src="https://img.shields.io/badge/Linux-Ubuntu_·_Fedora_·_AppImage-blue" alt="Linux: Ubuntu, Fedora, AppImage">
  <img src="https://img.shields.io/badge/built_with-Rust-B7410E" alt="Built with Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license"></a>
</p>

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/containers-dark.jpg"><img src="docs/images/containers-light.jpg" width="860" alt="The Colima Desk window on the Containers page: the sidebar with the connection's pages, containers grouped by Compose project with a running count, and the details of the selected container"></picture>
  <br>
  <sub>The Containers page. Every picture on this page shows the app over test tools, not a real machine or cluster.</sub>
</p>

<p align="center">
  <a href="#whats-new-in-03">What's new</a> ·
  <a href="#what-is-colima">What is Colima?</a> ·
  <a href="#what-you-get">What you get</a> ·
  <a href="#kubernetes-for-any-cluster">Kubernetes</a> ·
  <a href="#why-we-rewrote-colima-desk-in-rust">Why Rust</a> ·
  <a href="#replace-docker-desktop-or-orbstack">Replace Docker Desktop or OrbStack</a> ·
  <a href="#switching-in-5-minutes">Switching</a> ·
  <a href="#install">Install</a> ·
  <a href="#updates">Updates</a> ·
  <a href="#privacy">Privacy</a> ·
  <a href="#faq">FAQ</a>
</p>

## What's new in 0.3

Colima Desk started as a Mac app for Colima. Version 0.3 makes it one app for all the Docker and Kubernetes you work with, here and
elsewhere:

- **Local and remote in one place.** Colima machines on this computer, the Docker engines you already have (Docker Desktop, OrbStack,
  Podman, rootless Docker and others), Docker hosts over SSH or TLS, and any Kubernetes cluster in your kubeconfig.
- **Kubernetes for real clusters.** Pods, Workloads, Services, Ingresses, ConfigMaps, Secrets, Nodes and Events, built to stay fast on a
  cluster with 1,550 pods in more than 50 namespaces. A Cluster health card on Overview. Clusters with a sign-in (OIDC and other kubeconfig sign-in
  plugins) work too.
- **Many hosts at once.** Tags, favourites, search, and actions that run on several connections together (prune, pull, restart, check).
- **Linux, first class.** A .deb for Ubuntu and Debian, an .rpm for Fedora, an AppImage for the rest, with a tray icon, Start at login
  and desktop notifications.
- **Rebuilt in Rust.** One codebase for the Mac and Linux, drawn on the GPU. [Why we did it](#why-we-rewrote-colima-desk-in-rust).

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
engines already on this computer for you to add with one press:

- **Colima on this computer**: every Colima machine, in one connection.
- **An engine you already have**: Docker Engine, rootless Docker, Podman, Docker Desktop, OrbStack, Rancher Desktop or any other Docker
  engine with a local socket or Docker context (smaller ones such as kiri or arcbox too). Finding them only looks; it never starts
  anything.
- **A remote host**: Docker over SSH (tick hosts from your `~/.ssh/config`, many at once, or type `user@host`), or over TLS and TCP
  (import your Docker contexts and add the certificates). **Test** shows the engine version before you add it.
- **A Kubernetes cluster**: any context of any kubeconfig file. A cluster whose sign-in expired has a **Sign in** button: it runs your
  kubeconfig's own sign-in (the browser opens for OIDC), and **Cancel** stops it.

Each connection opens in a window of its own, so production and your laptop never share a screen by accident. Untick *Show this window
at startup* and the app opens straight on the connection you used last.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/manager-dark.jpg"><img src="docs/images/manager-light.jpg" width="760" alt="The Connection Manager: the actions Run Colima on this computer, Use an engine you already have and Connect to a remote host, and the list of connections with engines found on this computer"></picture>
</p>

### Many hosts, managed together

The **Connections** page is a table built for dozens of hosts: search, tag and status chips, sort, a Favourites section on top, and each
row with its reachability and round trip ("Reachable · 38 ms") and its engine version. Edit, duplicate, copy the SSH command or open a
terminal on the host. Select several and **Run on N connections**: prune images, pull an image, restart containers by name or label, or
check them all, a few at a time, with a result per host and **Retry** for the ones that failed. A host tagged `prod` asks a second time.

When a favourite stops answering for a minute, a desktop notification says so once, and once more when it is back.

### An overview first

Each connection opens on **Overview**: what runs, how many containers, images and volumes, and what needs you. If Docker Desktop or
OrbStack still holds containers, images or volumes, a card offers to copy them over.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-dark.jpg"><img src="docs/images/overview-light.jpg" width="760" alt="The Overview page of a Colima connection: the machine's state and the counts of containers, images and volumes"></picture>
</p>

### Machines without the flags

Create a Colima machine from a sheet instead of a command line: CPUs, memory, disk, engine and Kubernetes. Start, stop, restart or edit
it and watch Colima's own progress, with a download bar and Cancel. Each machine shows its state, its resources and its address to copy,
a terminal inside it, and deleting one keeps its data unless you say otherwise.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/machines-dark.jpg"><img src="docs/images/machines-light.jpg" width="760" alt="The Machines page: the machines with their state and engine, and the details of the selected machine"></picture>
</p>

### Containers and Compose projects, sorted for you

Containers are grouped by Compose project, with a running count per project. What is running comes first; stopped containers fold
away at the end. Start, stop, restart or delete a container or a whole project, open a published port in your browser, or start a new
container from a sheet. Each container has **Info, Stats, Logs, Terminal and Files** tabs. The same pages work on a remote Docker host.

### Logs you can actually read

Follow a container's logs live, pause, search, show timestamps, see stderr in red and ANSI colours as intended, then copy or save them.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/logs-dark.jpg"><img src="docs/images/logs-light.jpg" width="760" alt="The Logs tab of a container: timestamped lines, the search field and the follow, timestamps, pause, copy and save buttons"></picture>
</p>

### Kubernetes, for any cluster

Turn k3s on for a Colima machine, or open any cluster from your kubeconfig: EKS, GKE, AKS, k3s on a server, or your company's cluster
behind a sign-in. The Kubernetes pages are made for the cluster you run every day, not a demo cluster:

- **Pods that stay fast at scale.** The list draws only the rows on screen, so a cluster with 1,500 pods scrolls like one with 15.
  Search by name, namespace, node or status, pick a namespace (the picker has its own search), and sort by any column. Failing pods
  (CrashLoopBackOff, Error, ImagePullBackOff, Pending for more than 5 minutes) are marked, the count above the list says how many
  ("48 failing"), and **Failing Only** shows just them. The list refreshes quietly every 15 seconds and keeps your selection and scroll.
- **One pod, whole.** **Info** (status, uptime, node, IP, owner, QoS, each container's image, state, requests and limits, and its
  environment: a value from a Secret says where it comes from, never the value), **Logs** (container picker, the previous container
  after a restart, filter, copy), **Exec** (run a command and see its output and exit code), **Events**, **YAML** and **Stats**.
  **Open Shell in Terminal** opens `kubectl exec -it` in your own terminal. **Forward** a container port and the browser opens on it.
  **Restart** and **Delete** ask first, and say when a pod has no controller to bring it back.
- **Workloads.** Deployments, StatefulSets, DaemonSets, Jobs and CronJobs, with ready of desired ("2/3"), images, age, and a CronJob's
  schedule and last run. **Scale** and **Restart** (a rollout restart) in two presses; the detail lists the workload's pods.
- **Services and Ingresses.** Open a service in your browser through a port forward the app starts and reuses; a service that cannot be
  opened says why. Ingresses show hosts, paths, class and address, with **Open**.
- **ConfigMaps and Secrets.** Keys and values for config maps. Secrets list only their keys: a value is read when you press **Show**,
  and hidden again when you leave.
- **Nodes and Events.** Nodes with ready, roles, version, CPU and memory (and their use when metrics-server answers); not-ready and
  cordoned nodes are marked. Events newest first, with *Warnings only* on for a big cluster.
- **Cluster health on Overview.** Nodes ready, CPU and memory in use, workloads not fully ready and failing pods (each a link to its
  page), the last warnings, the namespaces and the server version. A Colima machine with Kubernetes on gets the same cards.

Every list is one `kubectl` call per kind, never one per row, and runs off the window's thread: the app stays responsive while a slow
cluster answers. When something fails, a sentence says what failed and what to do, not only kubectl's message.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/kube-overview-dark.jpg"><img src="docs/images/kube-overview-light.jpg" width="760" alt="Overview of a Kubernetes cluster with 1550 pods: namespaces, pods running, and the Cluster health card with nodes ready, CPU and memory in use, workloads ready, failing pods and the workloads not ready"></picture>
  <br>
  <sub>Overview of a test cluster with 1,550 pods in 54 namespaces on eight nodes.</sub>
</p>

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/kube-pods-dark.jpg"><img src="docs/images/kube-pods-light.jpg" width="760" alt="The Pods page: the namespace picker, search and the 48 failing filter above the pod list, and the Logs tab of the selected pod"></picture>
  <br>
  <sub>Pods, with the Info, Logs, Exec, Events, YAML and Stats tabs of the selected pod.</sub>
</p>

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/kube-workloads-dark.jpg"><img src="docs/images/kube-workloads-light.jpg" width="760" alt="The Workloads page: Deployments, StatefulSets, DaemonSets, Jobs and CronJobs, each deployment with its namespace, image, ready of desired and age; the ones not fully ready are marked"></picture>
  <br>
  <sub>Workloads: the ones not fully ready are marked.</sub>
</p>

### See what uses your computer

The **Activity Monitor** shows every machine and its running containers with CPU, memory, network and disk figures that refresh every
second, and Stop on the selected row.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/monitor-dark.jpg"><img src="docs/images/monitor-light.jpg" width="760" alt="The Activity Monitor: the machine with its running containers indented under it, each with CPU, memory, network and disk figures"></picture>
</p>

### Images, volumes and networks

Pull images with Docker Hub search and a tag picker, see which containers use each image, and prune what you no longer need. Create,
import, browse and clean up volumes; create, inspect and delete networks. Built-in networks and anything still in use are protected.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/images-dark.jpg"><img src="docs/images/images-light.jpg" width="760" alt="The Images page: images with their tags and sizes, and the details of the selected image"></picture>
</p>

### docker commands follow the engine you choose

Pick an engine with **Use for docker commands**, and `docker` and `docker compose` in your terminal talk to it. Looking at another
connection in the app never switches your context behind your back. The **Commands** page has the lines to copy, including a
`DOCKER_HOST` line for tools that skip Docker contexts.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/commands-dark.jpg"><img src="docs/images/commands-light.jpg" width="760" alt="The Commands page: the lines to copy for docker, docker compose and DOCKER_HOST"></picture>
</p>

### Always within reach

On the Mac a small llama in the menu bar, on Linux an icon in the system tray. It shows whether Colima is running, lists your machines
to start or stop and your running containers, and opens your saved connections (favourites first) without the Connection Manager.
Turn on **Start at login** in Settings and it is there when you sign in.

<p align="center">
  <img src="docs/images/containers-dark.jpg" width="760" alt="The Containers page in dark mode">
  <br>
  <sub>Light or dark, it follows your system.</sub>
</p>

## Why we rewrote Colima Desk in Rust

Colima Desk 0.1 and 0.2 were a native Mac app in Swift and SwiftUI. People asked for Linux, and a SwiftUI app cannot run there. We had
two choices: keep a Swift app for the Mac and write a second app for Linux, or move to one codebase for both. We chose one codebase.

Colima Desk 0.3 is written in Rust and draws its windows with [GPUI](https://www.gpui.rs), the GPU-accelerated UI framework made by the
team behind the [Zed](https://zed.dev) editor. The Swift app is retired: about 79,000 lines of Swift left the repository, and the same
app now builds for the Mac and for Linux from one source.

What it gives you:

- **Linux as a first-class platform**, not a port: the same pages and the same features as on the Mac.
- **Speed.** Every window is drawn on the GPU, and long lists are virtualised: only the rows on screen are built, so 1,500 pods or
  thousands of log lines scroll smoothly.
- **Simpler long-term maintenance.** One language, one test suite, one release pipeline. A fix or a feature lands on both systems at
  once, and the project stays small enough for a few people to look after for years.
- **The same safety rules everywhere.** The engine code that talks to Colima, Docker and Kubernetes is shared and tested against the
  same fake tools on both systems.

What stays the same:

- It still feels at home: on the Mac the menu bar item, SF Symbols, the login item and the app log in `~/Library/Logs`; on Linux the
  tray icon, the freedesktop autostart entry, notifications and your desktop's keyring.
- No account, no server, no telemetry. It still runs your own `colima`, Docker Engine and `kubectl`, and nothing else.
- MIT, free for any use.

What it means if you use 0.2: download the newest 0.3 from the Releases page and move it to Applications; it replaces 0.2.3 in place
(see [Updates](#updates)). Your machines, containers,
images and volumes live in Colima and Docker, so they stay exactly as they are. Choices in Settings start from their defaults, so
look them over once.

## Replace Docker Desktop or OrbStack

**Who it is for:** you use `docker` and `docker compose` every day, on a Mac or a Linux desktop, maybe with a few remote hosts and a
Kubernetes cluster or two, and you want a free, open-source setup you can use at work without a licence to track.

**What you keep**

- The same `docker` and `docker compose` command line, talking to a real Docker Engine. Your Dockerfiles and Compose files stay as they
  are.
- Images, volumes and networks, with a window to browse and clean them up.
- A local Kubernetes cluster (k3s) when you need one, and the clusters you already use.
- Your scripts and habits: anything that runs `docker` or `kubectl` today keeps running it.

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
| Kubernetes | Yes: k3s through Colima, and any cluster from your kubeconfig, local or remote, with pods, workloads, services, ingresses, config maps, secrets, nodes and events | Yes (kubeadm or kind) | Yes (single-node cluster) |
| Account to use the app | No | Not required by default (an organization can enforce sign-in) | – |
| Usage data sent by the app | None | "Send usage statistics", on by default, can be turned off | Collects usage data, per its privacy policy |
| Platforms | macOS 14+ on Apple silicon; Linux x86_64 (.deb, .rpm, AppImage) | Mac, Windows and Linux | macOS 14+ |

What the others offer that Colima Desk does not:

- **Docker Desktop** runs on Windows too, and has [Docker Extensions](https://docs.docker.com/extensions/) for third-party tools inside
  the app.
- **OrbStack** runs [full Linux machines](https://docs.orbstack.dev/machines/) of many distributions, gives containers
  [automatic domain names](https://docs.orbstack.dev/docker/domains) such as `container-name.orb.local`, and supports Intel Macs and
  macOS 14 or later.

If those matter to you, they are good tools. If what you want is Docker and Kubernetes, on your computer and on your servers, in a free,
open-source app, Colima Desk is for you.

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
   sheet checks the free disk space first. If one item fails, the rest go on, and **Try Again** copies only what failed.
4. **Point `docker` at the new machine** with **Use for docker commands**. It switches your Docker context (`colima` for the default
   machine, `colima-<name>` for the others); `docker context ls` shows them all.
5. **Quit the old app** and run `docker ps` or `docker compose up` as usual. To go back, the old app's context is still there:
   `docker context use desktop-linux` is Docker Desktop's, `docker context use orbstack` is OrbStack's.

## Works with what you already use

Colima Desk adds no runtime and no daemon of its own. It is a window onto the tools you already use:

- **Your machines are Colima profiles.** Machines you already have show up as they are, and a machine you create in the app is a normal
  Colima profile you can use from the terminal. Starting a machine from the app does not rewrite its `colima.yaml`.
- **Your containers are Docker Engine containers.** The app talks to each engine's own Docker socket (or over SSH or TLS to a remote
  one), so `docker ps` and the app agree.
- **Your remote hosts are your SSH config.** Hosts come from `~/.ssh/config` and connect with your own `ssh`, keys and agent;
  the saved connections hold no password or key.
- **Your clusters are your kubeconfig.** The Kubernetes pages use `kubectl` with your contexts and your sign-in plugins.
- **Nothing to undo.** Everything the app does is something you could have typed yourself. Stop using it and your machines, images,
  volumes and clusters are exactly where they were.

## Install

All downloads are on the [Releases page](https://github.com/manlybeachlabs/colima-desk/releases/latest).

### Mac

1. **Download** `Colima-Desk-<version>-macOS-Apple-silicon.dmg` from [Releases](https://github.com/manlybeachlabs/colima-desk/releases/latest) and move
   **Colima Desk** to Applications.
2. **Open it.** If Colima is missing, the app offers to install it. Prefer to do it yourself? `brew install colima docker`.

Requirements: macOS 14 (Sonoma) or later on a Mac with Apple silicon. Colima Desk is signed and notarized by Apple, and built and tested with
Colima 0.10.

Coming from Colima Desk 0.2 (the earlier Swift app)? Download 0.3 once from the Releases page; see [Updates](#updates).

### Linux

Three files for x86_64 are on the [Releases page](https://github.com/manlybeachlabs/colima-desk/releases/latest). Pick the one for your
system:

| Your system | The file | How it updates |
|---|---|---|
| Ubuntu 22.04 or later, Debian 12 or later, Linux Mint, Pop!_OS | `Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb` | by itself, through `apt` (asks for your password) |
| Fedora 42 or later | `Colima-Desk-0.3.2-Fedora-x86_64.rpm` | by itself, through `dnf` (asks for your password) |
| Any other distribution, or no admin rights | `Colima-Desk-0.3.2-Linux-x86_64.AppImage` | by itself, in place |

There is no apt or dnf repository yet: you install the file once, and the app keeps itself up to date from then on.

#### Ubuntu and Debian (.deb)

Paste this into a terminal. It downloads to `/tmp`, where apt can read the file, and installs it:

<!-- install-test: deb -->
```bash
cd /tmp
curl -fLO https://github.com/manlybeachlabs/colima-desk/releases/download/v0.3.2/Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb
sudo apt install ./Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb
```

Downloaded it with your browser instead? `sudo apt install ~/Downloads/Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb` works too. apt then
ends with *N: Download is performed unsandboxed as root … couldn't be accessed by user '_apt'*: that is a note, not an error (apt's own
helper cannot read your home folder), and the install has worked when it says *Setting up colima-desk*.

To remove it: `sudo apt remove colima-desk`.

#### Fedora (.rpm)

<!-- install-test: rpm -->
```bash
cd /tmp
curl -fLO https://github.com/manlybeachlabs/colima-desk/releases/download/v0.3.2/Colima-Desk-0.3.2-Fedora-x86_64.rpm
sudo dnf install ./Colima-Desk-0.3.2-Fedora-x86_64.rpm
```

To remove it: `sudo dnf remove colima-desk`.

#### Any distribution (AppImage)

Keep the AppImage in a folder of your own, such as `~/Applications`: updates replace the file in place, so it must stay where you put it.

<!-- install-test: appimage -->
```bash
mkdir -p ~/Applications && cd ~/Applications
curl -fLO https://github.com/manlybeachlabs/colima-desk/releases/download/v0.3.2/Colima-Desk-0.3.2-Linux-x86_64.AppImage
chmod +x Colima-Desk-0.3.2-Linux-x86_64.AppImage
./Colima-Desk-0.3.2-Linux-x86_64.AppImage &
```

If it stops with *Cannot mount AppImage, please check your FUSE setup*, install FUSE 3 (`sudo apt install fuse3`, or
`sudo dnf install fuse3`) and run it again; without admin rights, start it with `--appimage-extract-and-run` instead. The AppImage adds no
entry to the applications menu; tools such as [Gear Lever](https://flathub.org/apps/it.mijorus.gearlever) can add one. To remove it,
delete the file.

#### Check a download (optional)

Every release has a `SHA256SUMS` file. In the folder that holds the download:

<!-- install-test: checksum -->
```bash
curl -fLO https://github.com/manlybeachlabs/colima-desk/releases/download/v0.3.2/SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing
```

Each file you downloaded must say `OK`.

#### Then

Open **Colima Desk** from your applications menu (or run `colima-desk`; the AppImage by its file).

Requirements: a Wayland or X11 desktop with Vulkan graphics (Mesa's drivers are enough), `openssh-client` for remote hosts, and, for
Colima machines, KVM (your user in the `kvm` group). The tray icon needs a desktop with a system tray (on GNOME, the AppIndicator
extension); without one, closing the window asks before it quits. To use the system's Docker Engine directly, your user must be in the
`docker` group; the app shows the two commands when it is not.

Removing the app keeps your settings in `~/.config/colima-desk` and leaves Colima, its machines and Docker as they are.

## Updates

Colima Desk 0.3.1 and later update themselves, with a Software Update window like the Mac's Sparkle one: what is new, **Install
Update**, **Remind Me Later** or **Skip This Version**. It checks once a day (and at launch when the last check is older), and
**Check for Updates…** in the app menu and the menu bar or tray checks now. In Settings, **Check for updates automatically** and
**Download updates automatically** (installed when Colima Desk quits) are on by default; turn either off.

- **The Mac app and the AppImage** download the new version in the background and replace themselves in place.
- **The .deb and .rpm** download the new package and install it through `apt` or `dnf`; your system asks for your password
  (`pkexec`), as for any package.
- **Every update is signed.** The list of versions is signed with the same Ed25519 key that signed the updates of 0.2, and the app
  checks that signature and each package's size and SHA-256 before anything is installed; a package that does not match is deleted.
- **From 0.3.0:** 0.3.0 cannot update itself. Download 0.3.1 once from the
  [Releases page](https://github.com/manlybeachlabs/colima-desk/releases/latest) (on Linux, install the newer file the same way:
  `sudo apt install ./…deb`, `sudo dnf install ./…rpm`, or the new AppImage); from then on updates come by themselves.
- **From 0.2.3 (the Swift app on the Mac):** download the newest 0.3 from the
  [Releases page](https://github.com/manlybeachlabs/colima-desk/releases/latest) and move it to Applications over the old app. The
  0.2.3 updater will offer the move itself once 0.3 has proven its own updates, so nobody is moved to a version that cannot take the
  next one. Your machines, containers, images and volumes stay as they are.

## Privacy

- **No telemetry, no analytics, no account.** Colima Desk has no server of its own.
- **What it runs on your computer:** `colima`, `kubectl` with your contexts (and the sign-in plugins your kubeconfig names, when you
  press Sign in), `ssh` to the hosts you added, a few version checks to see which tools you have, and installers only when you press
  Install. Docker calls go straight to each engine's socket, or through SSH or TLS to the remote hosts you added.
- **What it sends over the network, and when:**
  - Docker Hub search and tag lookups (`hub.docker.com`), only while you type in the Pull Image sheet;
  - on the first-run and Install Colima pages, a request to `github.com/abiosoft/colima/releases/latest` and
    `github.com/lima-vm/lima/releases/latest` to see whether you are online and which version is current; when you press Install,
    the downloads of Colima, Lima and the docker command line from their GitHub and `download.docker.com` release pages.

  - the update check (on by default, once a day): a request for the signed list of versions on this project's GitHub Releases
    (`github.com/manlybeachlabs/colima-desk/releases/latest/download/…`), naming the app as `ColimaDesk/<version>`, and the download
    of the new version when there is one. Turn it off in Settings.

  Image pulls are made by your Docker Engine, not by the app. No system profile is sent.
- **What it writes:** its settings, saved connections (`connections.json`, never a password or key), the update settings and a list of
  actions on remote hosts (`activity.jsonl`, the newest 1000) in `~/.config/colima-desk` (or `$XDG_CONFIG_HOME/colima-desk`); its log
  ([below](#logs-and-bug-reports)); docker's current context in `~/.docker/config.json` when you choose **Use for docker commands**; on
  Linux, `~/.config/autostart/colima-desk.desktop` when you turn on Start at login, and passphrases you choose to save in your desktop's
  keyring (Secret Service).
- **Kubernetes secrets stay hidden.** The Secrets page lists only keys; a value is read when you press Show, and hidden again when you
  press Hide or leave the page.
- **It asks before anything destructive:** deleting a machine (its data kept by default), removing containers, images, volumes and
  networks, every prune, deleting or restarting a pod, and a second time when an action on several hosts includes one tagged `prod`.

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
<summary><b>Can I use it only for remote hosts or Kubernetes, without Colima?</b></summary>

Yes. Add a Docker host over SSH or TLS, or a cluster from your kubeconfig, and work with it. Colima is needed only for machines on
this computer.
</details>

<details>
<summary><b>Does it work with EKS, GKE or a cluster behind a company sign-in?</b></summary>

It works with any cluster `kubectl` can reach with your kubeconfig. When the kubeconfig uses a sign-in plugin (OIDC, a cloud CLI), the
app runs that plugin when you press **Sign in**, and **Cancel** stops it.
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
<summary><b>Why is 0.3 a Rust app? Is the Mac app worse now?</b></summary>

One codebase is what lets the app run on Linux and stay easy to maintain. On the Mac it keeps the menu bar item, the system's symbols,
the login item and the same pages, and lists are faster than before. See
[Why we rewrote Colima Desk in Rust](#why-we-rewrote-colima-desk-in-rust).
</details>

<details>
<summary><b>Does it run on Intel Macs, older macOS, Windows or ARM Linux?</b></summary>

Not yet. Colima Desk 0.3 needs macOS 14 or later on Apple silicon, or Linux on x86_64.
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
package and is shown in the app under **About > Licences**.

Colima Desk is an independent project, not affiliated with or endorsed by the Colima project, Docker, Inc. or OrbStack. Docker and
Docker Desktop are trademarks of Docker, Inc.; OrbStack is a trademark of its owner; Kubernetes is a trademark of The Linux Foundation.
Other names belong to their owners.

## Made by Manly Beach Labs

Colima Desk is a free app from [Manly Beach Labs](https://manlybeachlabs.com/?utm_source=colima-desk&utm_medium=github&utm_campaign=readme&utm_content=website):
independent apps. Good software. Better living. Follow
[@manlybeachlabs on X](https://x.com/manlybeachlabs?utm_source=colima-desk&utm_medium=github&utm_campaign=readme&utm_content=x).
