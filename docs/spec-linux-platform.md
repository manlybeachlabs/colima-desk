# Spec: the Linux platform (LNX-T2: start at login, links, notifications, secrets, the Docker group page)

What only Linux needs, in `desk_platform::linux` (the only crate with `cfg(target_os)`) and one page in `desk_ui`. Behaviour and words follow
the Swift app (Settings "Start at login", the permissions and first-run words); the way follows the freedesktop standards, over pure-Rust
D-Bus (`zbus`, `oo7`), with no C library. Ids `linux-S01` to `linux-S24`. Parts owned by other jobs (the tray, GNOME and KDE checks) take
the ids above S24 in the same file.

Safety rules for every scenario below: tests never name the person's own `~/.config/autostart`, keyring, notification server or tray;
they use a temporary config folder and a private D-Bus session. The app never runs `sudo` on its own and never writes outside its own files except the one
autostart entry the person asked for and what the person's own Install Colima button puts under `~/.local` (spec-install-colima: the
owner asked for the install in round 1, so that page runs `pkexec` or `sudo` for the QEMU and kvm group steps, only when its button is pressed).

```gherkin
Feature: Start at login

  Scenario: linux-S01 On writes the autostart entry, off removes it
    Given Settings and a normal (not sandboxed) session
    When the person turns Start at login on
    Then `$XDG_CONFIG_HOME/autostart/colima-desk.desktop` exists (`~/.config` when the variable is unset), a Desktop Entry of Type=Application
    with Name, Exec (the app's command, quoted as the specification says), Icon and Terminal=false
    And turning it on again changes nothing and leaves no temporary file
    And turning it off deletes the file, and turning off what is already off is not an error

  Scenario: linux-S02 An entry the desktop turned off counts as off
    Given the entry says `Hidden=true` or `X-GNOME-Autostart-enabled=false` (what GNOME, KDE and Xfce write when the person switches it off there)
    Then Start at login reads as off, and turning it on writes the entry again as enabled

  Scenario: linux-S03 A folder that cannot be written is a plain error
    When the entry cannot be written or removed
    Then the error reads "Could not change Start at login: <path>: <reason>", and Settings shows it in its toast, like the Swift app's
    "Could not change launch at login: <reason>"

  Scenario: linux-S04 In a Flatpak sandbox the Background portal is used
    Given `/.flatpak-info` exists
    Then Start at login asks `org.freedesktop.portal.Background.RequestBackground` with `autostart`, `commandline` and a reason
    And it reads as "unknown" (the portal has no way to ask), and a missing portal is a plain error naming the portal

Feature: Opening links and files

  Scenario: linux-S05 A link goes to the desktop's own program
    When the app opens an https link (About, Help, a container's published port)
    Then it runs `xdg-open <link>` with the link as one argument, never through a shell

  Scenario: linux-S06 Only web links and real paths are opened
    Then only http and https links open (not file:, javascript:, ftp:, a link with a space or control character, or one that starts with "-")
    And a path opens only when it is absolute and exists

  Scenario: linux-S07 No xdg-open is a plain error
    When xdg-open is not installed, or finds no program
    Then the error reads "Could not open it: xdg-open is not installed (install xdg-utils)" or "Could not open it: <reason>"

  Scenario: linux-S08 In a Flatpak sandbox the OpenURI portal is used
    Then a link goes to `org.freedesktop.portal.OpenURI.OpenURI` as is, and a path as a percent-encoded `file://` URI

Feature: Notifications

  Scenario: linux-S09 A notification with a button comes back as the page to open
    When the app notifies "Machine default stopped" with the button "Open Machines"
    Then `org.freedesktop.Notifications.Notify` gets the app name, the summary, the body, the button and `desktop-entry=colima-desk`
    And the key of a pressed button (or `default`, a click on the body) comes back to the app, which opens that page
    And a dismissal comes back with the specification's reason, and silence ends at the wait the caller gave

  Scenario: linux-S10 A server without actions gets a plain notification
    Given the server's capabilities do not list `actions`
    Then the notification is sent without buttons

  Scenario: linux-S11 Dismissal and silence
    When the person dismisses the notification, or does nothing
    Then the app hears "closed" with the reason, or "timed out" after the wait

  Scenario: linux-S12 Do not disturb holds it back
    Given Settings' own switch is on, or the server's `Inhibited` property is true (Plasma's Do Not Disturb)
    Then nothing is sent, and the answer says which one held it back (GNOME hides banners in the shell itself)

  Scenario: linux-S13 No notification service is a plain error
    Then the error reads "No notification service is running on this desktop: <reason>", and the app goes on

Feature: Secrets

  Scenario: linux-S14 A secret goes to the keyring and is read back after a restart
    Given a Secret Service (GNOME Keyring, KWallet, KeePassXC) is running
    When the app saves a secret under `colima-desk/<target id>/<name>`
    Then it is an item with the attributes application=colima-desk and key=<key> in the default collection, read back by a new store
    And saving again replaces it, deleting removes only that key, and deleting a key that is not there is not an error

  Scenario: linux-S15 No keyring is a plain error
    Given no Secret Service answers
    Then every call fails with "The system's secret store is not available: no keyring answered; start GNOME Keyring, KWallet or KeePassXC
    with the Secret Service turned on (<reason>)", and nothing is written to a file instead

Feature: The Docker group page

  Scenario: linux-S16 Not in the docker group
    Given the app cannot use `/var/run/docker.sock` (permission denied) and the person is not in the docker group
    Then the page "Docker needs a permission" explains it in two sentences and shows `sudo usermod -aG docker <login name>` and `newgrp docker`,
    each in its own box with a Copy button

  Scenario: linux-S17 No docker group at all
    Given the system has no group called docker
    Then the first command is `sudo groupadd docker`

  Scenario: linux-S18 In the group but not in this session
    Given /etc/group lists the person in docker and this session does not have the group yet
    Then the page says to log out and in again, with `newgrp docker` as the quick way

  Scenario: linux-S19 No socket or no daemon is not a group problem
    Then a missing socket reads "Docker is not running here" with `sudo systemctl enable --now docker`, and a socket nothing answers on
    reads "Docker is stopped" with `sudo systemctl start docker`

  Scenario: linux-S20 This page never runs sudo
    Then the Docker permission page only copies text to the clipboard; the Copy button reads "Copied" for two seconds; a command that is not on the page cannot be copied
    Note (reversed for the install, owner decision 6): the Install Colima page (`spec-install-colima.md`) does run an administrator step when the person presses its button: locally `pkexec <program>` (the desktop's own dialog; with no polkit agent a terminal with `sudo`), over SSH `sudo -n` after an alert that names the host, and Colima, Lima and the Docker command go into `~/.local` with no administrator at all

  Scenario: linux-S21 A login name is checked before it is shown in a command
    Then a name with anything but letters, digits, ".", "_" or "-" (or starting with "-") shows `$USER` instead

  Scenario: linux-S22 The look
    Then the page has the title "Docker permission", the explanation, the command boxes (monospace, selectable text, Copy at the right), a
    "Check again" button, and under "Or run Docker as yourself" the rootless commands; light and dark follow the kit

  Scenario: linux-S23 Check again
    When the person presses Check again
    Then the facts are read again; when the socket answers, the page says "Docker is reachable" and no command shows

  Scenario: linux-S24 Rootless Docker
    Given `$XDG_RUNTIME_DIR/docker.sock` exists
    Then the page also says that a Docker running as the person was found there
```

## Where it is built

| Scenario | Code | Test |
|---|---|---|
| S01 to S04 | `crates/desk_platform/src/linux/autostart.rs` | `tests/linux_autostart.rs` |
| S05 to S08 | `src/linux/open.rs` | `tests/linux_open.rs` |
| S09 to S13 | `src/linux/notify.rs` | `tests/linux_notify.rs` (a mock server on a private bus) |
| S14, S15 | `src/linux/secrets.rs` over `src/secrets.rs` (the trait of job r4) | `tests/linux_secrets.rs` (a real GNOME Keyring on a private bus) |
| S16 to S21 | `crates/desk_state/src/permissions.rs` | its own tests |
| S22 to S24 | `crates/desk_ui/src/permissions/` | `crates/desk_ui/tests/permissions.rs`, pictures |

## Part 2: the tray icon, the launcher panel and working without a tray (LNX-001, LNX-002, `linux-S25` to `linux-S42`)

This part is **the tray icon, the launcher panel and working without a tray** (LNX-001, LNX-002: `linux-S25` to `linux-S42`). The behaviour and the words come from the Swift menu bar ([spec-menubar.md](spec-menubar.md), `Sources/FeatureMenuBar`);
this part says what changes on Linux. Standards: freedesktop StatusNotifierItem (SNI) and its DBusMenu, over the session bus, with `ksni` on `zbus`
(pure Rust, Unlicense; no C library, no GPL).

```gherkin
Feature: The tray icon (a StatusNotifierItem)

  Scenario: linux-S25 The app puts one icon in the tray
    Given a desktop with a StatusNotifierWatcher and a host (KDE, Cinnamon, XFCE, GNOME with the AppIndicator extension)
    When the app starts
    Then one item with the id "colima-desk" and the title "Colima Desk" is registered on the session bus, once

  Scenario: linux-S26 The icon shows what Colima is doing (menubar-S01 to S04)
    Then the icon is whole while a machine runs, faint while every machine is stopped, half-faint while one starts or stops,
      and carries a badge dot when something went wrong
    And the tooltip reads "Colima running", "Colima stopped", "Colima changing state" or "Colima error"

  Scenario: linux-S27 Light and dark icons
    Given the desktop's panel is dark (colour scheme "prefer dark")
    Then the glyph is drawn light, and on a light panel dark; the icon is sent as pixmaps in 22, 32 and 48 pixels (ARGB), so no icon theme is needed
    And when the scheme changes the icon follows without a restart

  Scenario: linux-S28 Click opens the panel, middle click opens the window
    When the person clicks the icon (Activate, with the pointer's position)
    Then the launcher panel opens (linux-S31), and a second click closes it
    When the person middle-clicks (SecondaryActivate)
    Then the app window opens and comes to the front

  Scenario: linux-S29 The tray menu has the same actions (right click)
    Then the menu (DBusMenu) lists, in this order: the header (disabled), "Open Colima Desk", a "Machines" header with one submenu per machine
      ("default · Running") holding Start or Stop, "Settings…", "Quit Colima Desk"
    And choosing an item sends the same event as the panel's button with that meaning
    And a machine that is starting or stopping has no Start or Stop item (menubar-S08)

Feature: The launcher panel

  Scenario: linux-S30 What the panel shows
    Then from the top: the header ("default running · 3 containers", "2 machines running · 14 containers", "No machine running", "default starting…",
      "No machines yet", "Colima not installed"), "Open Colima Desk", a Machines section with one row per machine (name, state, Start or Stop),
      a Containers section (each running machine's Compose projects by name, then its lone containers, ten entries at most, as menubar-S24 to
      S29), "Check for Updates…" (it opens the Software Update window, updates-S22), "Settings…" and "Quit Colima Desk"
    And while the list loads it says "Looking for machines…"; when reading fails it says the sentence with "Try Again" (menubar-S10, S12, S13)
    And more than eight machines show the first eight and "N more in Colima Desk…" (menubar-S14), long names are shortened in the middle

  Scenario: linux-S31 Where the panel opens
    Given the person clicked the icon at the point (x, y)
    Then the panel is a small borderless window, 320 points wide, with its edge next to the pointer and kept inside the screen
    And when no position is known (opened by keyboard, or a desktop that sends 0, 0) it opens at the top right of the screen, 8 points from the edges
    And on Wayland, where a window cannot choose its place, the compositor places it and nothing breaks

  Scenario: linux-S32 The panel closes when it loses focus
    When the person clicks elsewhere, switches window or presses Escape
    Then the panel closes, and nothing it showed is lost (the next open reads the machines again)
    And choosing an action closes it

  Scenario: linux-S33 Start and Stop in a row (menubar-S05 to S09)
    Given the machine "work" is stopped
    When the person presses Start
    Then the row says "Starting…" with no button, then "Running"; a failure shows its sentence in the row and the machine keeps its state

  Scenario: linux-S34 Stop on a machine with running containers asks (menubar-S33)
    Given default has 12 running containers
    When the person presses Stop on its row
    Then the main window opens with "Stop default?" and nothing stops until the person agrees; with no running container Stop acts at once

  Scenario: linux-S35 Open, Settings and Quit are events for the app
    When the person chooses "Open Colima Desk", "Settings…" or "Quit Colima Desk"
    Then the app gets one event (OpenWindow, OpenSettings, Quit), and the window opens on the page or the quit question of Settings
      (Quit with machines running asks as menubar-S17, S36)

Feature: Working without a tray

  Scenario: linux-S36 No tray is found
    Given GNOME without the AppIndicator extension, or no StatusNotifierWatcher, or a watcher with no host
    When the app starts
    Then it does not wait for a tray: the app lives in the dock or the launcher as any window does, and no error shows

  Scenario: linux-S37 Closing the window without a tray never hides the app
    Given there is no tray
    When the person closes the last window
    Then the app asks once or quits as Settings > General > "When quitting with machines running" says (menubar-S17, S36) and never keeps running unseen
    Given there is a tray
    Then closing the window leaves the app in the tray

  Scenario: linux-S38 Settings says so once
    Given there is no tray
    Then Settings > General shows one notice: "No system tray found. Colima Desk stays in your dock or launcher, and closing the window quits it.
      On GNOME, the AppIndicator extension adds a tray." with Dismiss
    And after Dismiss it never shows again (the choice is saved), and with a tray it never shows

  Scenario: linux-S39 A tray that appears later is used
    Given the app started with no tray and the person turns the AppIndicator extension on
    Then the app registers its icon, the notice goes away and closing the window leaves the app in the tray

  Scenario: linux-S40 A tray that goes away is noticed
    Given a tray was in use and the watcher leaves the bus
    Then the app treats it as no tray (linux-S36 to S14), and registers the icon again when the watcher returns

Feature: Safe tests and rules

  Scenario: linux-S41 Tests never touch the person's session
    Then every test of the tray runs against a private bus (`dbus-run-session`), a temporary XDG_CONFIG_HOME and XDG_DATA_HOME, and a private
      StatusNotifierWatcher written for the test; a test that finds the real session bus refuses to run

  Scenario: linux-S42 No sudo, no Docker, no real machine
    Then the tray and the panel only read and change what the app's clients give them (the fake world in the demo); they never run sudo and never write
      outside the app's own folders
```

Ids (test ids of the panel): `menubar.panel`, `menubar.header`, `menubar.open`, `menubar.machines`, `menubar.machine.<name>`,
`menubar.machine.<name>.start`, `menubar.machine.<name>.stop`, `menubar.more`, `menubar.loading`, `menubar.error`, `menubar.retry`,
`menubar.settings`, `menubar.quit`. Tray menu ids (DBusMenu labels' ids, the same as the events): `menubar-open`, `menubar-machine-<name>-start`,
`menubar-machine-<name>-stop`, `menubar-settings`, `menubar-quit`.

## Part 3: packages and the release job (REL-004, REL-005, `linux-S60` to `linux-S71`)

Colima Desk for Linux ships as three packages built from one release build of `apps/colima_desk`: a `.deb`, an `.rpm` and an
AppImage. `Scripts/package-linux.sh` builds them; `Scripts/release-linux.sh` runs it on the build machine in an Ubuntu 22.04
container and install-tests the files in containers (there is no GitHub Actions, D-058); it publishes nothing. Facts and commands: [release-linux.md](release-linux.md). Ids `linux-S60` to `linux-S71`.

| fact | value |
|---|---|
| App id (desktop file, icon, AppStream, window class) | `cx.castle.colima-desk` |
| Command | `colima-desk` (the binary `colima_desk` is installed under this name) |
| Version | one `VERSION` file; the tag is `v<VERSION>`; a pre-release is `0.3.0-beta.1` |
| `.deb` | `Colima-Desk-<version>-Ubuntu-Debian-x86_64.deb` (the package's own version inside is the version with `-` of a pre-release as `~`) |
| `.rpm` | `Colima-Desk-<version>-Fedora-x86_64.rpm` (the package's own version-release inside is `<version>-1`; release `0.<pre-release>` for a pre-release) |
| AppImage | `Colima-Desk-<version>-Linux-x86_64.AppImage` |
| Checksums | one `<file>.sha256` per package and a `SHA256SUMS` file |

```gherkin
Feature: Linux packages

  Scenario: linux-S60 One script builds all three
    Given a release build of colima_desk
    When Scripts/package-linux.sh runs
    Then dist/linux/ holds the .deb, the .rpm, the AppImage and their checksums, all with the version of VERSION (or --version)

  Scenario: linux-S61 The desktop file is valid
    Then packaging/cx.castle.colima-desk.desktop passes desktop-file-validate
    And it names the app "Colima Desk", the command colima-desk, the icon cx.castle.colima-desk and StartupWMClass cx.castle.colima-desk

  Scenario: linux-S62 The icon set
    Then the icon exists at 16, 24, 32, 48, 64, 128, 256 and 512 pixels in hicolor/<size>/apps/cx.castle.colima-desk.png
    And every size is made from the brand kit's macOS icon (refs/brand-kit/macOS/app-icon-1024.png, by packaging/make-icons.sh), the
      scalable icon is the kit's app-icon.svg and the Mac's packaging/mac/ColimaDesk.icns is the kit's own (R07 old-6)

  Scenario: linux-S63 AppStream metainfo is valid
    Then the metainfo passes appstreamcli validate (with the release of this version in it)

  Scenario: linux-S64 The .deb installs, starts and uninstalls cleanly
    Given a throw-away Debian or Ubuntu container
    When the .deb is installed with apt, its dependencies are pulled in, and colima-desk starts under Xvfb
    Then the process stays up and its window opens
    And dpkg -r removes every file the package put on the system

  Scenario: linux-S65 The .rpm installs, starts and uninstalls cleanly
    Given a throw-away Fedora container
    When the .rpm is installed with dnf and colima-desk starts under Xvfb
    Then the process stays up and its window opens
    And rpm -e removes every file the package put on the system

  Scenario: linux-S66 The AppImage runs without installing
    When the AppImage is run (extract-and-run where FUSE is missing)
    Then the app starts and nothing is written outside the app's own config and data folders

  Scenario: linux-S67 The app is in the desktop menu
    Given the package is installed
    Then the menu lists "Colima Desk" in Development with its icon, and its launcher runs colima-desk

  Scenario: linux-S68 The .deb and .rpm update through the package manager; the AppImage updates itself
    Then the .deb and .rpm do not update themselves (apt or dnf do)
    And the AppImage is the Velopack update path (job desk_update): it is the file `vpk pack` makes from the same release folder (the one
      that is published; updates-S34), with the same app id, version and icon

  Scenario: linux-S69 The release job runs locally, builds from a clean checkout and never publishes
    Given a clean checkout (a dirty tree is refused)
    When Scripts/release-linux.sh runs
    Then it builds the Linux packages in a throw-away Ubuntu 22.04 container, checks that the binary needs glibc 2.35 or less, and copies them to the output folder
    And it installs each package in throw-away containers of other distributions and exits non-zero when one fails
    And it uploads and publishes nothing

  Scenario: linux-S70 No GPL code is shipped
    Then cargo deny check licenses bans passes for the workspace and the package files carry the MIT licence

  Scenario: linux-S71 A wrong input stops the script
    When the binary is missing, the version is not semver, or a tool (cargo-deb, cargo-generate-rpm, vpk) is missing
    Then the script stops and says which one
```
