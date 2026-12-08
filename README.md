<!-- For editors: every claim here comes from docs/spec-*.md or the code; change the spec first, then this page. The pictures in
     docs/images are window-only captures of the debug app on the in-memory fake world (busy-20), taken with an Accessibility flow's
     `snap:` step (Scripts/ui/axlib.py) at 1280x800, light and dark; never of a real machine (the newer ones come from
     Scripts/ui/flows/readme-pictures-light.yaml and readme-pictures-dark.yaml). Scripts/gate.sh --checks checks the links and the brand
     rules. This page is for people who have never heard of the app: developer material lives in docs/development.md and CONTRIBUTING.md.
     The sections "What is Colima?" and "Replace Docker Desktop or OrbStack" also state facts about Colima, Docker Desktop and OrbStack:
     each comes from that project's own pages, linked in the text, as read in December 2026. Recheck those pages before changing them. -->

<p align="center">
  <img src="docs/images/app-icon.png" width="128" height="128" alt="The Colima Desk icon">
</p>

<h1 align="center">Colima Desk</h1>

<p align="center"><b>Colima, as a native Mac app.</b></p>

<p align="center">
  Your Colima machines, containers, Compose projects and Kubernetes pods in one calm window and in the menu bar.<br>
  It drives the same <code>colima</code>, Docker Engine and <code>kubectl</code> you already use, so nothing is hidden and nothing is locked in.
</p>

<p align="center">
  <a href="https://github.com/manlybeachlabs/colima-desk/releases/latest"><img src="https://img.shields.io/badge/Download_for_Mac-free-0E7C66?style=for-the-badge&logo=apple&logoColor=white" alt="Download Colima Desk for Mac (free)" height="44"></a>
</p>

<p align="center">
  <b>Free and open source (MIT). No account, no telemetry.</b><br>
  <sub>macOS 26 or later · Apple silicon · signed and notarized by Apple · <a href="https://github.com/manlybeachlabs/colima-desk/releases/latest">Release notes</a></sub>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-0.2.3-0E7C66" alt="Version 0.2.3">
  <img src="https://img.shields.io/badge/macOS-26%2B-blue" alt="macOS 26 or later">
  <img src="https://img.shields.io/badge/Apple_silicon-arm64-blue" alt="Apple silicon">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license"></a>
</p>

<p align="center">
  <img src="docs/images/containers-light.png" width="860" alt="The Colima Desk window on the Containers page: the sidebar with the Docker, Kubernetes, Colima and General groups, containers grouped by the Compose projects blog, metrics and shop, and the Info tab of the selected container shop-web-1">
  <br>
  <sub>The Containers page. Every picture on this page shows the app's built-in demo world, not a real machine.</sub>
</p>

<p align="center">
  <a href="#what-is-colima">What is Colima?</a> ·
  <a href="#what-you-get">What you get</a> ·
  <a href="#replace-docker-desktop-or-orbstack">Replace Docker Desktop or OrbStack</a> ·
  <a href="#how-it-improves-your-day">How it improves your day</a> ·
  <a href="#switching-in-5-minutes">Switching in 5 minutes</a> ·
  <a href="#works-with-what-you-already-use">Works with what you already use</a> ·
  <a href="#install">Install</a> ·
  <a href="#updates">Updates</a> ·
  <a href="#privacy">Privacy</a> ·
  <a href="#faq">FAQ</a>
</p>

## What is Colima?

[Colima](https://github.com/abiosoft/colima) describes itself as *container runtimes on macOS (and Linux) with minimal setup*. If you
know Docker, think of it as the part that makes `docker` work on a Mac: containers need a Linux kernel, so Colima starts a small Linux
virtual machine and runs Docker Engine (or containerd) inside it. Your `docker` and `docker compose` commands on the Mac talk to that
engine.

- **Built on Lima.** The name means *Containers on Lima*: Colima uses [Lima](https://github.com/lima-vm/lima) to create and run the
  virtual machine.
- **Your choice of engine for the machine.** Apple Virtualization (`vz`, macOS's own Virtualization framework), with Rosetta for Intel
  (amd64) images; [Krunkit](https://github.com/libkrun/krunkit) on Apple silicon; or QEMU.
- **Kubernetes when you want it.** `colima start --kubernetes` adds a [k3s](https://github.com/k3s-io/k3s) Kubernetes cluster to the machine.
- **Several machines.** Each Colima *profile* is its own machine, with its own CPUs, memory, disk and Docker engine (`colima start work`).
- **Free and open source.** Colima is released under the MIT license and installs with `brew install colima`; the `docker` command line
  comes separately (`brew install docker`).

Colima itself is a command line tool. **Colima Desk is the Mac app on top of it**: every machine Colima Desk shows is a Colima profile,
and everything it does goes through `colima`, Docker Engine and `kubectl`.

## What you get

### Machines without the flags

Create a Colima machine from a sheet instead of a command line: CPUs, memory, disk, engine and Kubernetes. Start, stop, restart or edit
it and watch Colima's own progress, with a download bar and Cancel. Each machine shows its state, its resources and its address to copy,
and deleting one keeps its data unless you say otherwise.

On a Mac that can run it, new machines use the **Krunkit** engine, which gives unused memory back to the Mac while the machine keeps
running; **Apple Virtualization** (with Rosetta for Intel images) is one click away.

<p align="center">
  <img src="docs/images/machines-light.png" width="760" alt="The Machines page: the machines default (running, with the Docker marker and the VZ badge) and work (stopped), and the Info tab of default with its engine, CPUs, memory, disk, Kubernetes switch, Docker socket and address">
</p>

### Kubernetes, one switch away

Turn Kubernetes on or off for a machine and Colima sets up k3s for you. Then browse pods and services, follow a pod's logs, open a shell
in it, and open a service in your browser through a port forward the app starts and reuses.

### Containers and Compose projects, sorted for you

Containers are grouped by Compose project, with a "3/4" running count and a colour per project. What is running comes first; stopped
containers fold away under one header at the end, one press from view. Start, stop, restart or delete a container or a whole project,
and open a published port in your browser from its row.

### Logs you can actually read

Follow a container's logs live, pause, search with next and previous, show timestamps, see stderr in red and ANSI colours as intended,
then copy or save them. A Compose project shows every service's lines together, in time order, each in its service's colour.

<p align="center">
  <img src="docs/images/logs-light.png" width="760" alt="The Logs tab of the container shop-web-1: timestamped lines with stderr lines in red, the search field and the follow, timestamps, colours, pause, copy, save and clear buttons">
</p>

### A terminal in every container

Open a shell in any running container, or in the machine itself, right in the window. It follows the window's size and shows the exit
code when the shell ends.

### See what uses your Mac

Each container has CPU, memory, network and disk charts. The **Activity Monitor** shows every machine and, under it, its running
containers, with figures that refresh every second, a totals line and Stop on the selected row.

<p align="center">
  <img src="docs/images/monitor-light.png" width="760" alt="The Activity Monitor: the machine default with its fourteen running containers indented under it, each with CPU, memory, network and disk figures, the stopped machine work below, and a totals line at the bottom">
</p>

### Images, volumes and networks

Pull images with Docker Hub search, a tag picker and progress per layer; see which containers use each image, and prune what you no
longer need, with the space freed shown. Create, import, browse and clean up volumes; create, inspect and delete networks. Built-in
networks and anything still in use are protected.

<p align="center">
  <img src="docs/images/images-light.png" width="760" alt="The Images page: images in use with their tags, sizes and an amd64 badge on an Intel image, an Unused group folded at the end, and the Info of nginx:1.27 with the containers that use it">
</p>

### The menu bar, always within reach

A small llama in the menu bar shows whether Colima is running, changing, stopped or in trouble. Its menu lists your running containers and
Compose projects, each with its ports, Logs, Terminal, Restart and Stop, plus a submenu per machine to start, stop or choose it for docker
commands. The Dock icon shows only while a window is open.

### docker commands follow the machine you choose

Pick a machine with **Use for docker commands**, and `docker` and `docker compose` in Terminal talk to it. Looking at another machine in
the app never switches your context behind your back, and if you switch it yourself in Terminal, the app follows you. The **Commands**
page has the right lines to copy for each machine, including a `DOCKER_HOST` line for tools that skip Docker contexts.

<p align="center">
  <img src="docs/images/commands-light.png" width="760" alt="The Commands page: docker and docker compose in Terminal use default, with commands to copy for Docker, Compose, running an example container and the DOCKER_HOST line">
</p>

### Quit your way

When machines are running, quitting asks once whether to stop them too or keep them running. Tick "Don't ask again" and the app
remembers; you can change your mind in Settings > General.

### Stays up to date by itself

Colima Desk checks for a new version once a day, downloads it in the background and installs it when you quit. Every update is signed and
checked before it is installed.

<p align="center">
  <img src="docs/images/monitor-dark.png" width="760" alt="The Activity Monitor in dark mode: the machine default with its running containers and their figures">
  <br>
  <sub>Light or dark, it follows your Mac.</sub>
</p>

## Replace Docker Desktop or OrbStack

**Who it is for:** you develop on a Mac with Apple silicon, you use `docker` and `docker compose` every day, and you want a free,
open-source setup you can use at work without a licence to track.

**What you keep**

- The same `docker` and `docker compose` command line, talking to a real Docker Engine. Your Dockerfiles and Compose files stay as they
  are.
- Images, volumes and networks, with a window to browse and clean them up.
- A local Kubernetes cluster (k3s) when you need one, with pods, logs and shells in the app.
- Your scripts and habits: anything that runs `docker` today keeps running it.

**What changes**

- The engine underneath is Colima, which on its own is a command line tool. Colima Desk gives it the window and the menu bar.
- Machines are explicit: you choose CPUs, memory and disk per machine, and you can keep several (for example one for work, one for a
  side project).
- `docker` follows the machine you pick with **Use for docker commands** (a Docker context named `colima` or `colima-<name>`).

**What it costs:** nothing. Colima and Colima Desk are both free and MIT-licensed, for personal and commercial use alike.

### Side by side

As of December 2026, from each product's own pages (linked under the table). A dash means we did not find it stated there, not that the
feature is missing.

| | Colima Desk + Colima | Docker Desktop | OrbStack |
|---|---|---|---|
| Price for work use | Free, any use | Free for personal use, education, non-commercial open source and small businesses (fewer than 250 employees and less than $10 million annual revenue); a paid subscription for professional use in larger organizations | Free for personal, non-commercial use; business and commercial use need a licence ($8 per user per month on its pricing page) |
| Licence | Open source (MIT) | Docker Subscription Service Agreement (built with open-source components) | Closed source (some components open source) |
| `docker` CLI and Compose | Yes, a real Docker Engine | Yes, included | Yes, an unmodified Docker Engine |
| Kubernetes | Yes (k3s, through Colima) | Yes (kubeadm or kind) | Yes (single-node cluster) |
| Account to use the app | No | Not required by default (an organization can enforce sign-in) | – |
| Usage data sent by the app | None | "Send usage statistics", on by default, can be turned off | Collects usage data, per its privacy policy |
| Platforms | macOS 26+ on Apple silicon | Mac, Windows and Linux | macOS 14+ |

What the others offer that Colima Desk does not:

- **Docker Desktop** runs on Windows and Linux as well as the Mac, and has
  [Docker Extensions](https://docs.docker.com/extensions/) for third-party tools inside the app.
- **OrbStack** runs [full Linux machines](https://docs.orbstack.dev/machines/) of many distributions, gives containers
  [automatic domain names](https://docs.orbstack.dev/docker/domains) such as `container-name.orb.local`, and supports Intel Macs and
  macOS 14 or later.

If those matter to you, they are good tools. If what you want is Docker and Kubernetes on your Mac in a free,
open-source app, Colima Desk is for you.

Sources: Docker Desktop's [licence terms](https://docs.docker.com/subscription/desktop-license/),
[pricing](https://www.docker.com/pricing/), [overview](https://docs.docker.com/desktop/),
[Mac install](https://docs.docker.com/desktop/setup/install/mac-install/),
[Kubernetes](https://docs.docker.com/desktop/features/kubernetes/) and
[settings](https://docs.docker.com/desktop/settings-and-maintenance/settings/); OrbStack's [pricing](https://orbstack.dev/pricing),
[FAQ](https://docs.orbstack.dev/faq), [terms](https://docs.orbstack.dev/legal/terms),
[privacy policy](https://docs.orbstack.dev/legal/privacy), [Kubernetes](https://docs.orbstack.dev/kubernetes/) and
[menu bar](https://docs.orbstack.dev/menu-bar); Colima's [README](https://github.com/abiosoft/colima). Prices and terms change: check
those pages before you decide.

## How it improves your day

- **Light on memory.** On a Mac that can run it, new machines use the Krunkit engine, which gives unused memory back to your Mac while
  the machine keeps running.
- **Everything in view.** Logs with search and colours, a terminal in any container or machine, live CPU, memory, network and disk
  charts, and Compose projects grouped with a running count, without a terminal tab per `docker logs -f`.
- **One place for Kubernetes.** Turn k3s on for a machine, then browse pods and services, follow logs, open a shell and open a service
  in your browser, beside your containers.
- **Nothing locked in.** Machines are Colima profiles, containers are Docker Engine containers, the cluster is plain k3s. Your CLI
  scripts, Makefiles and CI habits keep working, with or without the app.
- **No licence to track and no account.** Free for any use, no sign-in, no telemetry.

## Switching in 5 minutes

1. **Install Colima Desk** (see [Install](#install)). On first run it checks for Colima and the docker command line and, if one is
   missing, installs it with Homebrew when you press **Install with Homebrew**.
2. **Create a machine** in one click (or from the sheet, with the CPUs, memory and disk you want) and start it.
3. **Coming from Docker Desktop?** Keep Docker Desktop running and choose **File > Migrate from Docker Desktop…**. It copies:
   - **images**, with their tags and platforms (an amd64 image stays amd64);
   - **volumes**, with their data and labels;
   - **containers**, re-created stopped with their image, command, environment, ports, restart policy, labels (so Compose projects
     group again), mounts and user networks.

   Docker Desktop is only read: its images, volumes and containers stay as they are. Names already on the machine are skipped. A
   container that uses a folder of your Mac works on Colima only when that folder is shared with the machine; the sheet tells you which.

   **Coming from OrbStack?** The app has no copy from OrbStack. Your Dockerfiles and Compose files work unchanged, so `docker compose up`
   pulls or builds what it needs on the new machine.
4. **Point `docker` at the new machine** with **Use for docker commands** on the Machines page or in the menu bar. It switches your
   Docker context (`colima` for the default machine, `colima-<name>` for the others); `docker context ls` shows them all. The
   **Commands** page has the lines to copy, including a `DOCKER_HOST` line for tools that ignore Docker contexts.
5. **Quit the old app** and run `docker ps` or `docker compose up` as usual. If you want to go back, the old app's context is still
   there: `docker context use desktop-linux` is Docker Desktop's.

## Works with what you already use

Colima Desk adds no runtime and no daemon of its own. It is a window onto the tools Colima already uses:

- **Your machines are Colima profiles.** Machines you already have show up as they are, and a machine you create in the app is a normal
  Colima profile you can use from Terminal. Starting a machine from the app does not rewrite its `colima.yaml`.
- **Your containers are Docker Engine containers.** The app talks to each machine's own Docker socket, so `docker ps` and the app agree,
  and changes you make in Terminal show up in the window.
- **Your cluster is plain k3s.** The Kubernetes pages use `kubectl` with Colima's own context.
- **Nothing to undo.** Everything the app does is something you could have typed yourself. Stop using it and your machines, images and
  volumes are exactly where Colima keeps them.

Coming from Docker Desktop or OrbStack? See [Switching in 5 minutes](#switching-in-5-minutes).

## Install

1. **Download** the latest disk image from [Releases](https://github.com/manlybeachlabs/colima-desk/releases/latest), open it and drag
   **Colima Desk** to Applications. It is signed with a Developer ID and notarized by Apple.
2. **Open it.** The first run checks for Colima and the docker command line (and, on Macs that can use it, Krunkit). If one is missing,
   press **Install with Homebrew** and the app installs them, one at a time. Prefer to do it yourself? In Terminal:

   ```bash
   brew install colima docker
   ```

3. **Create your first machine** in one click, or keep using the machines you already have.

Requirements: macOS 26 or later on a Mac with Apple silicon. Colima Desk is built and tested with Colima 0.10.

## Updates

Updates arrive by themselves: Colima Desk checks once a day, downloads in the background and installs when you quit. Choose **Check for
Updates…** in the app menu or the menu bar menu to check right away. The update feed and the disk image must both carry a valid
signature, so a changed or foreign update is refused. You can turn automatic checks and downloads off in Settings > General.

## Privacy

- **No telemetry, no analytics, no account.** Colima Desk has no server of its own.
- **What it runs on your Mac:** `colima`, `kubectl` on Colima's own contexts, a few version checks to see which tools you have, and
  `brew install` only when you press Install with Homebrew. Docker calls go straight to each machine's Docker socket.
- **What it sends over the network:** Docker Hub search and tag lookups when you use Pull Image, and the daily update check. No system
  profile is sent. Image pulls are made by your machine's Docker Engine.
- **What it writes:** its own settings, Colima's Docker contexts, and a log of finished operations in `~/Library/Logs/Colima Desk`.
- **It asks before anything destructive:** deleting a machine (its data kept by default), removing containers, images, volumes and
  networks, and every prune.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## FAQ

<details>
<summary><b>Do I still need Colima?</b></summary>

Yes. Colima Desk is a Mac app for Colima, not a replacement. It runs the `colima` you have, and its first run can install Colima and the
docker command line with Homebrew for you.
</details>

<details>
<summary><b>Will it change my existing machines or their <code>colima.yaml</code>?</b></summary>

No. Your machines show up as they are. Starting or restarting a machine from the app leaves its `colima.yaml` alone; only Create and Edit
save settings, because that is the change you asked for.
</details>

<details>
<summary><b>Which machine does <code>docker</code> in Terminal use?</b></summary>

The one you choose with **Use for docker commands**; the app never switches it on its own. While that machine is stopped, `docker` keeps
pointing at it (and says it cannot connect) instead of quietly talking to something else.
</details>

<details>
<summary><b>What happens to my machines when I quit?</b></summary>

If machines are running, the app asks once whether to stop them or keep them running, and can remember your answer. Machines you keep
running stay up after the app quits.
</details>

<details>
<summary><b>Is Colima Desk free for work?</b></summary>

Yes. Colima Desk and Colima are both free and open source under the MIT license, for personal and commercial use, in a company of any
size. There is no paid tier, no licence key and no account.
</details>

<details>
<summary><b>Can I go back to Docker Desktop or OrbStack?</b></summary>

Yes. Colima Desk does not remove or change the other apps: migrating from Docker Desktop only reads it. Open the old app again and point
`docker` back at it with `docker context use` (`docker context ls` lists the contexts; Docker Desktop's is `desktop-linux`). Your Colima
machines stay where they are until you delete them.
</details>

<details>
<summary><b>Does it run on Intel Macs or older macOS?</b></summary>

No. Colima Desk needs macOS 26 or later on Apple silicon.
</details>

<details>
<summary><b>Does it collect any data?</b></summary>

No. There is no telemetry, no analytics and no account. See [Privacy](#privacy) for the only network calls it makes.
</details>

## Contributing

Colima Desk is open source and contributions are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md); how the app is built, tested
and put together is in [docs/development.md](docs/development.md).

## Community
   [Github Discussion](https://github.com/manlybeachlabs/colima-desk/discussions)


## License

Colima Desk is released under the [MIT license](LICENSE). Third-party packages and their licences are listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Colima Desk is an independent project, not affiliated with or endorsed by the Colima project, Docker, Inc. or OrbStack. Docker and
Docker Desktop are trademarks of Docker, Inc.; OrbStack is a trademark of its owner; Kubernetes is a trademark of The Linux Foundation.
Other names belong to their owners.

## Made by Manly Beach Labs

Colima Desk is a free app from [Manly Beach Labs](https://manlybeachlabs.com/?utm_source=colima-desk&utm_medium=github&utm_campaign=readme&utm_content=website):
independent apps. Good software. Better living. Follow
[@manlybeachlabs on X](https://x.com/manlybeachlabs?utm_source=colima-desk&utm_medium=github&utm_campaign=readme&utm_content=x).
