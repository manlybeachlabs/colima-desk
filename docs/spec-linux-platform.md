# Spec: the Linux platform (LNX-T2: start at login, links, notifications, secrets, the Docker group page)

What only Linux needs, in `desk_platform::linux` (the only crate with `cfg(target_os)`) and one page in `desk_ui`. Behaviour and words follow
the Swift app (Settings "Start at login", the permissions and first-run words); the way follows the freedesktop standards, over pure-Rust
D-Bus (`zbus`, `oo7`), with no C library. Ids `linux-S01` to `linux-S24`. Parts owned by other jobs (the tray, GNOME and KDE checks) take
the ids above S24 in the same file.

Safety rules for every scenario below: tests never name the person's own `~/.config/autostart`, keyring, notification server or tray;
they use a temporary config folder and a private D-Bus session. The app never runs `sudo` and never writes outside its own files except the one
autostart entry the person asked for.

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

  Scenario: linux-S20 The app never runs sudo
    Then the page only copies text to the clipboard; the Copy button reads "Copied" for two seconds; a command that is not on the page cannot be copied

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
