<!-- For editors: every claim here comes from docs/spec-*.md or the code; change the spec first, then this page. The pictures in
     docs/images are window-only captures of the debug app on the in-memory fake world (busy-20), taken with an Accessibility flow's
     `snap:` step (Scripts/ui/axlib.py) at 1280x800, light and dark; never of a real machine (the newer ones come from
     Scripts/ui/flows/readme-pictures-light.yaml and readme-pictures-dark.yaml). Scripts/gate.sh --checks checks the links and the brand
     rules. This page is for people who have never heard of the app: developer material lives in docs/development.md and CONTRIBUTING.md. -->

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
  <a href="#what-you-get">What you get</a> ·
  <a href="#works-with-what-you-already-use">Works with what you already use</a> ·
  <a href="#install">Install</a> ·
  <a href="#updates">Updates</a> ·
  <a href="#privacy">Privacy</a> ·
  <a href="#faq">FAQ</a>
</p>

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

## Works with what you already use

Colima Desk adds no runtime and no daemon of its own. It is a window onto the tools Colima already uses:

- **Your machines are Colima profiles.** Machines you already have show up as they are, and a machine you create in the app is a normal
  Colima profile you can use from Terminal. Starting a machine from the app does not rewrite its `colima.yaml`.
- **Your containers are Docker Engine containers.** The app talks to each machine's own Docker socket, so `docker ps` and the app agree,
  and changes you make in Terminal show up in the window.
- **Your cluster is plain k3s.** The Kubernetes pages use `kubectl` with Colima's own context.
- **Nothing to undo.** Everything the app does is something you could have typed yourself. Stop using it and your machines, images and
  volumes are exactly where Colima keeps them.

Coming from Docker Desktop? **File > Migrate from Docker Desktop…** copies your images, volumes and containers into a Colima machine.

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

## License

Colima Desk is released under the [MIT license](LICENSE). Third-party packages and their licences are listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Colima Desk is an independent project, not affiliated with or endorsed by the Colima project. Docker and Kubernetes are trademarks of
their respective owners.

## Made by Manly Beach Labs

Colima Desk is a free app from [Manly Beach Labs](https://manlybeachlabs.com/?utm_source=colima-desk&utm_medium=github&utm_campaign=readme&utm_content=website):
independent apps. Good software. Better living. Follow
[@manlybeachlabs on X](https://x.com/manlybeachlabs?utm_source=colima-desk&utm_medium=github&utm_campaign=readme&utm_content=x).
