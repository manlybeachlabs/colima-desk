# Spec: updates (Velopack in the Rust app; Sparkle in the frozen Swift app)

Version 0.3. Colima Desk updates itself. The behaviour the person sees is the one the Swift app has had since 0.2 (check once a day and on
request, release notes, "Install Update", two switches in Settings); what changes is the machinery:

| | Swift app 0.2.x (frozen, no new features) | Rust app 0.3 |
|---|---|---|
| updater | Sparkle 2.10.1 (`Sources/ColimaDesk/Updates.swift`) | Velopack (`velopack` crate 1.3.39, MIT), wrapped by the crate `desk_update` |
| systems | the Mac | the Mac `.app` and the Linux AppImage (Velopack); `.deb` and `.rpm` through a signed package list and the system's own admin prompt (updates-S25 to S29) |
| feed | `appcast.xml` (EdDSA signed) | `releases.<os>-<channel>.json` next to the packages, signed with Ed25519 (updates-S12) |
| package | disk image | Velopack `.nupkg` (full, and delta when the old package is on disk) |
| channels | one | `stable` and `beta` |

The first half of this page (updates-S01 to updates-S08) keeps the ids of the Sparkle spec: they say the same thing for the Rust app. The
second half (updates-S09 and later) is new. The Swift app keeps the Sparkle facts of the old spec in `Scripts/build-app.sh` and
`Sources/ColimaDesk/Updates.swift`; its test cases are the `CASE-UPD` rows of [test-cases-updates.md](test-cases-updates.md).

## Who does what

- `desk_update` (this crate) owns everything that is not drawing: the settings file, the feed address, the check, the download, the
  checksum and signature checks, the apply and relaunch, the schedule ("is a check due"), the words, and the Sparkle hand-over item.
- The app reaches it through the trait `desk_update::Updates` (async, executor-neutral, the same shape as the clients of
  `desk_model::clients`: every call fails with a `DeskError` that has a code, one plain sentence and a hint). `desk_model` has no updates
  client yet; the coordinator moves the trait there when the Settings page needs it.
- The pages (Settings > General > Updates, the app menu, the menu bar, the About page) only show `UpdateStatus` and call `Updates`. The
  Software Update window (updates-S17 to updates-S24, `crates/desk_ui/src/updates/`) is one of them: `desk_ui` links no updater, so the
  window talks to a small trait of plain types (`desk_ui::updates::UpdatesPort`) that the app implements over `Updates`
  (`apps/colima_desk/src/updates.rs`).
- Velopack's own work: the `Update` binary that sits next to the app (`UpdateMac` in `Contents/MacOS` on the Mac; inside the AppImage on
  Linux) extracts the new package and swaps it in. The crate `velopack` talks to it. `vpk pack` (CI, REL-005) makes the packages.
- The Mac package: `Scripts/package-mac.sh --velopack` builds the `.app` as it always has, then runs `vpk pack` (osx) on it, so the
  app carries `UpdateMac` and `sq.version`, and writes the full and delta `.nupkg`, the feed and the disk image ([the Mac package](#the-mac-package)).
  The release Mac (ops `release/sign-release.sh`) passes its Developer ID and notary profile to the same script.

## Facts

| fact | value |
|---|---|
| default feed | `https://github.com/manlybeachlabs/colima-desk/releases/latest/download` (`feed::DEFAULT_FEED_URL`, the one place it is written); the feed file is `<feed>/releases.<os>-<channel>.json`, packages are `<feed>/<FileName>` |
| channel | `stable` (default) or `beta` (`Channel`; Settings shows neither: 0.3.1 has no beta feed and a stored `beta` reads as stable, updates-S10); the Velopack channel a copy reads is `<os>-<channel>` with os `osx` on the Mac and `linux` on Linux (`Channel::velopack_name`: `osx-stable`, `osx-beta`, `linux-stable`, `linux-beta`), so the Mac and Linux feeds sit in one GitHub release without colliding (`releases.osx-stable.json`, `releases.linux-stable.json`, each with its `.sig`; `vpk pack --channel linux-stable`); the feed file of the channel is read, so a beta never reaches a stable person |
| settings file | `updates.json` in the app's config folder (the caller of `desk_update` gives the folder; the file is written atomically): `automatic_checks` (true), `automatic_downloads` (true), `channel`, `feed_url` (none: the default), `last_checked`, `skipped_version` (none), `remind_after` (none; seconds since 1970) |
| check interval | 86400 seconds (once a day); also once at launch when the last check is older than that |
| signature | Ed25519 over the bytes of `releases.<os>-<channel>.json` (and of `linux-packages.<channel>.json`), in the same name plus `.sig` (base64 of the 64 raw bytes); the public key is `feed::FEED_PUBLIC_KEY_BASE64`: the owner's update key, the one the Swift app's Sparkle trusts (D-058, `GSB8J9es9X3QRr9OCa9BEwJtG26bDTz07N/aFFWQAJQ=`); `Scripts/sign-feed.py` signs and checks (updates-S30) |
| package list | `linux-packages.<channel>.json` next to the release assets: `{"version", "notes", "deb": {"file", "size", "sha256"}, "rpm": {...}}`; written (unsigned) by `Scripts/package-linux.sh`, signed by `Scripts/sign-feed.py` |
| install kind | `/usr/share/colima-desk/install-kind` (`deb` or `rpm`), written into each package by `Scripts/package-linux.sh`; the AppImage has none |
| user agent | `ColimaDesk/<version>`; nothing else is sent (no system profile, no install id) |
| timeout | 30 seconds for the feed, 10 minutes for a package |

```gherkin
Feature: Updates

  Scenario: updates-S01 Check for Updates… in the app menu
    When the person chooses Colima Desk > Check for Updates… (right after About Colima Desk)
    Then the person is told that Colima Desk is up to date, shown the newer version with its notes and "Install Update", or told in
      one plain sentence what went wrong, with what to do

  Scenario: updates-S02 Check for Updates… in the menu bar
    When the person chooses Check for Updates… in the menu bar menu
    Then the same happens as updates-S01 (the menu bar calls Updates::check)

  Scenario: updates-S03 Settings > General > Updates
    Then the General pane has an "Updates" group: "Check for updates automatically" (Once a day), "Download updates automatically"
      (Installed when Colima Desk quits), and "Colima Desk <version>" with "Last checked: Today at 09:12"
      (or Never) and a Check for Updates… button
    And the switches and the channel are the app's own settings: a change is written to updates.json, and only when it is a change
    And "Download updates automatically" is dimmed while automatic checks are off

  Scenario: updates-S04 On by default, once a day
    Given an installed release copy with the real key
    Then it checks at launch when the last check is a day old or older, and once a day while it runs, without asking
    And a newer version is downloaded in the background when "Download updates automatically" is on

  Scenario: updates-S05 A copy that cannot update says so
    Given a copy that is neither an installed Velopack app nor a .deb or .rpm install (cargo run, the tests, a program run from a build
      folder on a computer that has the package installed), a copy with the placeholder key (32 zero bytes: a build made before the
      release key was set), or a test copy that points at the public feed
    Then the updater never starts: no request, nothing written to updates.json
    And Check for Updates… says "Updates are off" with the reason ("This copy of Colima Desk does not update itself"; "This version
      does not update itself yet: new versions are on github.com/manlybeachlabs/colima-desk/releases" for a copy with no key, the only
      copy that says it), and the Settings switches are off and dimmed with the reason
    And a .deb or .rpm install is not one of these: it updates itself (updates-S25 to S29)

  Scenario: updates-S06 An older build finds, installs and relaunches as the newer one
    Given build N installed (the .app on the Mac, the AppImage on Linux) and a feed that offers N+1
    When the person chooses Check for Updates… and presses Install Update
    Then the package of N+1 is downloaded, its checksum is checked, the app quits, N+1 replaces it in place and starts; About reads N+1

  Scenario: updates-S07 A damaged package or a wrong signature is refused
    Given a feed whose package was changed after the feed was written (one byte), or whose feed file does not match its signature,
      or a feed signed with another key
    When the person checks for updates and installs
    Then the update is refused with a plain error (nothing is installed, the damaged file is deleted) and the running version stays

  Scenario: updates-S08 No network from tests
    Then no test, smoke or live run contacts the public feed: a test copy checks only a local test feed (http://127.0.0.1 or a folder)

  Scenario: updates-S09 Install Update, in two ways
    Given an update was found
    When the person presses Install Update
    Then the package is downloaded if it is not on disk yet (with progress, 0 to 100), then the window says "Ready to Install" and
      Install and Relaunch quits the app and relaunches it as the new version (updates-S17 to updates-S19 draw it)
    And when "Download updates automatically" is on and the person does not press it, the downloaded update is applied when Colima Desk
      quits, without relaunching; with it off nothing is installed until the person presses Install and Relaunch (S32)

    And a check while an update is ready still reads the feed (Check for Updates… and the daily check): the same release leaves it ready;
      a newer release than the ready one is offered in its place and the waiting package is deleted (with "Download updates automatically"
      on the newer one is downloaded, otherwise it is "available"); a feed that cannot be read just now leaves the ready one ready

  Scenario: updates-S10 Channels, and the Betas that are not there yet
    Given the Update channel is Stable (the default)
    Then the feed file releases.<os>-stable.json is read; a version newer than the installed one is offered
    And choosing Stable after a Beta never downgrades the installed version: it waits for the next stable version that is newer
    And for 0.3.1 there is no beta feed: Settings does not offer Beta (`UpdaterConfig::beta_channel` is false in the app), and a
      `"channel": "beta"` already stored in updates.json is read as stable (the status says stable, the stable feed file is read); the code
      path stays (`beta_channel: true` reads releases.<os>-beta.json) for a later release
    And a version with a "-" part (0.3.1-beta.1, 0.3.1-test.2) is never published on the stable channel: Scripts/package-linux.sh,
      Scripts/release-linux.sh and Scripts/package-mac.sh --velopack refuse it (Scripts/check-release-version.sh) unless the build is
      marked a test build (--test-version, or --test-id on the Mac); the reason is the feed address, releases/latest/download, which
      GitHub resolves to the newest release that is not a pre-release, so a pre-release published as a "stable" feed would be missing
      or would replace the real one; release-linux.sh passes --channel through
    And Betas, later: how a beta feed will be hosted is open (another fixed address next to latest/download, or a feed in a branch or
      on a site); nothing of that is decided or built in 0.3.1

  Scenario: updates-S11 The feed address
    Given Settings > General > Updates > Advanced > Feed address (an empty field means the default)
    Then an https address, a loopback address (http://127.0.0.1:<port>, http://localhost) or a folder on this computer is accepted
    And any other http address is refused with "The update feed must use https" and nothing is written
    And COLIMA_DESK_UPDATE_FEED=<address> names a feed for that run only (an end-to-end run, a person trying a local feed): it is checked
      by the same rules, shown as the feed address while it is in use, and never written to updates.json; the next start is on the saved
      feed again; an address typed in Settings is the person's own, is saved, and replaces the run's feed

  Scenario: updates-S12 The feed is signed
    Given a feed file and its .sig
    Then the app reads the package list only if the signature verifies with the public key it carries
    And a feed without a signature, with a wrong one, or an altered feed is refused (updates-S07)
    And the package checksums of the feed (SHA-256, size) are then trusted, so a package is as safe as the key
    And a test feed (updates-S08) is checked with a test key the test passes in, never with the release key (updates-S30)
    And the same holds for the package list of a .deb or .rpm copy (updates-S26)

  Scenario: updates-S13 Words and errors in plain English
    Then every failure of the updater is a sentence without a trailing period and a hint: no network ("Could not reach the update
      server", "Check your connection and try again"), the feed missing, the signature wrong ("The update could not be verified", "It
      was not installed. Try again later or download Colima Desk again"), a damaged package, a full disk, a failed apply
    And a failed check keeps the last good "Last checked"

  Scenario: updates-S14 The last Swift build hands over to the Rust Mac app
    Given a Mac on Swift 0.2.x (Sparkle, the frozen appcast.xml)
    When the last Swift release is published
    Then its appcast.xml ends with one item whose enclosure is the first Rust Mac build (the .app that vpk pack makes, zipped), signed
      with the existing Sparkle EdDSA key, with the same bundle id and a higher sparkle:version than every Swift build
    And Sparkle installs it once; from then on the app updates through Velopack (the app carries UpdateMac and sq.version)
    And the Sparkle feed stays online, frozen, for a year (D-045)

  Scenario: updates-S15 First launch after the hand-over keeps the person's two switches
    Given the person had turned "Check for updates automatically" or "Download updates automatically" off in the Swift app
    When the Rust app starts for the first time and finds no updates.json
    Then it writes updates.json with the same two values (the Mac bridge reads Sparkle's two preferences once; Linux has none and
      uses the defaults)

  Scenario: updates-S16 Nothing else is touched
    Then the updater writes only updates.json, Velopack's package folder (~/Library/Caches/velopack/<id>/packages on the Mac, beside
      the AppImage's cache on Linux) and the app itself; it never reads Docker, Kubernetes or Colima state

  Scenario: updates-S17 One Software Update window
    Then every answer of the updater is shown in one window titled "Software Update", with the app icon at the left and the words at
      the right, in Colima Desk's own look (castle_kit and the theme tokens; light and dark; the Mac and Linux)
    And the window is as big as its screen, as Sparkle's is: only "update found" with release notes is the tall one (560 by 420 points,
      the notes box scrolls); every other screen is a small window 420 points wide and as tall as its content (the icon at the left,
      the title, one line, the bar or spinner, the buttons at the bottom right; about 120 to 165 points), with nothing cut and nothing
      scrolling
    And when the screen changes (found, then downloading, then ready) the window changes its size and keeps its top-left corner where
      it was, so it does not jump across the display (`Window::resize`; the Mac sets the content size, X11 keeps the origin)
    And the window is reused: asking again (the app menu, the menu bar, Settings, an automatic check) brings the open one forward and
      never makes a second; closing the last other window does not quit the app while it is open
    And it shows one screen at a time: update found (S18), downloading, ready, installing (S19), checking, up to date, error, updates off (S20)

  Scenario: updates-S18 Update found: notes, the download box, Skip, Remind, Install
    Given an automatic check found 0.3.2, or Check for Updates… did, and this copy is 0.3.1
    Then the window reads "A new version of Colima Desk is available!" in bold, then "Colima Desk 0.3.2 is now available—you have 0.3.1.
      Would you like to download it now?", then "Release Notes:" and the notes of the feed in a box that scrolls
    And the notes are the feed's Markdown read as plain text: headings, bullets, **bold**, `code` and links; a link opens in the browser
      (http and https only; any other address is only its words); a feed with no Markdown but HTML shows the HTML made plain
    And the box "Automatically download and install updates in the future" is the "Download updates automatically" switch of Settings:
      pressing it changes the switch at once, and Settings shows the change
    And the buttons are Skip This Version (left, apart), Remind Me Later and Install Update (filled, answers Return)
    And Install Update downloads the package (S19); Remind Me Later (and Esc, and the window's close button) closes the window and keeps
      automatic checks quiet for a day (`remind_after`, now plus 86400 seconds); Skip This Version closes it and keeps automatic checks
      quiet about this version for good (`skipped_version`), while a newer version is announced and a manual check still shows it

  Scenario: updates-S19 Downloading, ready, installing
    When the person presses Install Update
    Then the window reads "Downloading update…" with a bar from 0 to 100 and the size as "4.2 MB of 18.9 MB", and Cancel
    And Cancel stops the download at once and the window is the found screen again: the transfer is aborted (Velopack's, and the .deb or
      .rpm download of S27; a server that has gone silent is left too), the partial file is deleted, a finished download that Cancel
      raced with is dropped, and pressing Install Update again downloads from the start and works
    And when it is downloaded the window reads "Ready to Install", "Colima Desk will quit and reopen as 0.3.2", with Later and
      Install and Relaunch (filled, Return); Later closes the window and keeps the update for the quit (installed when Colima Desk
      quits while the download switch is on, updates-S09) and the menu bar's item (S22)
    And Install and Relaunch starts the installer, the window reads "Installing…" with a spinner, and the app quits; when the installer
      cannot start the window shows the error (S20) and the app keeps running
    And on a .deb or .rpm copy the same words stand: "Install Update", then "Installing…" while the system installs; the line under
      "Ready to Install" adds "Your system will ask for your password to install it." (`UpdateStatus::needs_admin`: true when the copy
      is a .deb or .rpm and is not root, so `pkexec` will ask; false for root, the AppImage and the Mac app)

  Scenario: updates-S20 Checking, up to date, error, off
    When the person chooses Check for Updates…
    Then the window opens (in front) and reads "Checking for updates…" with a spinner until the updater answers
    And "You're up to date!" with "Colima Desk 0.3.1 is currently the newest version available." and OK, when nothing newer exists
    And when a check, a download or the install fails: the plain sentence of the error in bold and its hint under it (`desk_update::words`,
      updates-S13), and OK
    And on a copy that cannot update (updates-S05): "Updates are off" with the reason as a sentence, and OK
    And OK (Return, Esc) closes the window; an automatic check that finds nothing or fails opens nothing and says nothing

  Scenario: updates-S21 An automatic check that finds an update opens the window quietly
    Given "Check for updates automatically" is on
    When the daily check finds a version that is not skipped and not reminded later in the last 24 hours
    Then the window opens at the found screen without taking the keyboard from the app the person is using (on the Mac the app is not
      activated), and nothing is announced in any other way
    And with "Download updates automatically" on, the update is downloaded first and the window opens at "Ready to Install"
    And a skipped or reminded version is not downloaded ahead of time by an automatic check, and the window stays closed
    And an update that was downloaded in an earlier run and is still waiting is announced the same way at the first due check

  Scenario: updates-S22 Where the window is asked for
    Then Colima Desk > Check for Updates… on the Mac, "Check for Updates…" in the menu bar menu and its panel, and the Check for Updates…
      button of Settings > General > Updates (its rows stay as they are) all open the window and check (S20)
    And while an update is downloaded and ready, the menu bar menu (and its panel) starts with "Update Ready: Install and Relaunch…",
      which opens the window at "Ready to Install"; it goes when the update is installed or none is ready
    And asking for the window when an update is already found or on its way shows that, and starts no second check

  Scenario: updates-S23 Keys
    Then Return presses the filled button of the screen, Esc the answer that asks for nothing (Remind Me Later, Later, Cancel, OK); while
      "Installing…" shows, neither does anything

  Scenario: updates-S24 A world to drive the window with
    Given a fake world (`--backend fake`) or a test build
    Then the environment scripts its updater (`desk_update::FakeUpdates::from_env`; nothing touches the network or updates.json):
      `COLIMA_DESK_FAKE_UPDATE=0.3.2` (a check finds 0.3.2, and the automatic check at launch does), `COLIMA_DESK_FAKE_UPDATE_DOWNLOADS=1`
      (the download switch is on), `COLIMA_DESK_FAKE_UPDATE_PACE_MS` (a download takes this long), `COLIMA_DESK_FAKE_UPDATE_CHECK_MS`
      ("Checking…" shows this long), `COLIMA_DESK_FAKE_UPDATE_FAIL=check|download|apply|off`, `COLIMA_DESK_FAKE_UPDATE_NOTES`,
      `COLIMA_DESK_FAKE_UPDATE_CURRENT`; with none of them the copy is up to date and nothing happens by itself
    And pictures of every screen are `castle_render --page update --state <name>` (`desk_ui::updates::STATES`)

    Then the updater writes only updates.json, Velopack's package folder (~/Library/Caches/velopack/<id>/packages on the Mac,
      $XDG_CACHE_HOME/colima-desk/velopack/packages on Linux, mode 0700: updates-S33), the .deb/.rpm cache folder (~/.cache/colima-desk/updates, mode 0700) and the app itself (through
      Velopack, or through the package manager for a .deb or .rpm); it never reads Docker, Kubernetes or Colima state

  Scenario: updates-S25 A .deb or .rpm copy is a system-package copy
    Given the package wrote /usr/share/colima-desk/install-kind with the word deb or rpm
    And the running program is /usr/bin/colima-desk (the one the package installed)
    Then the updater runs: the same daily check, the same window, the same words as a Velopack copy
    And a program run from anywhere else (cargo run) on a computer that has the package, a file with another word, and the AppImage
      (which carries no such file) are not system-package copies
    And the engine is chosen in this order: installed by Velopack, then install-kind, else a copy that cannot update (updates-S05)

  Scenario: updates-S26 The package list is signed
    Given the feed folder or address has linux-packages.<channel>.json and its .sig next to the release assets
    When the copy checks (Stable reads linux-packages.stable.json, Beta reads linux-packages.beta.json: a .deb/.rpm list has no os part)
    Then the list is read only if its signature verifies with the key (updates-S12); a missing .sig, a changed list or another key is
      refused with "The update could not be verified" (updates-S07)
    And a version newer than the installed one (version order, a pre-release before its release, 0.3.2-test.2 after 0.3.2-test.1) is
      "available" with the notes of the list; the same or an older version is "up to date", decided first: a list with nothing newer is
      no error even when it has no package for this system
    And the entry for this system (deb or rpm) must be a plain file name ending .deb or .rpm: a name with a folder, a drive or a
      query is refused

  Scenario: updates-S27 The package download is checked, and a damaged one deleted
    When the package of the new version downloads (with progress, 0 to 100) into ~/.cache/colima-desk/updates (a folder of the user's
      own: updates-S33; with neither XDG_CACHE_HOME nor HOME there is no such folder and updates are off, never a folder in /tmp)
    Then its size and SHA-256 are the ones of the signed list, or the file is deleted and the update is refused with "The downloaded
      update is damaged" (updates-S07)
    And the signed list is kept beside the file, so a later step can check both again

  Scenario: updates-S28 Install Update runs the package manager with the desktop's admin prompt
    Given a downloaded package of the list
    When the person presses Install Update
    Then the list, its signature, and the file's size and SHA-256 are checked again; a file that changed in the cache since the
      download is deleted and refused (updates-S07)
    And a .deb runs `pkexec apt-get install -y <file>`, an .rpm `pkexec dnf install -y <file>`: the desktop's own password prompt; when
      Colima Desk already runs as root it runs the command directly
    And when the install succeeds the cache file and the saved list are removed, Colima Desk quits and /usr/bin/colima-desk starts again
      (after this process has gone), and About reads the new version
    And a cancelled prompt (or a refused password) is one plain error, "The update was not installed" with "Colima Desk keeps running as
      it was. Press Install Update to try again": nothing changed, the app keeps running, the package stays in the cache
    And a copy with no pkexec (not root) says "The update could not be installed" with "Download it from the releases page"
    And a package manager that fails says "The update could not be installed" and keeps running as it was

  Scenario: updates-S29 Quitting never asks for the admin password
    Given a .deb or .rpm copy with a downloaded update and "Download updates automatically" on
    When the person quits Colima Desk
    Then nothing is installed and no prompt appears (a prompt at quit would surprise)
    And the package stays in the cache, and the next launch finds it (its saved list still verifies and is newer than the installed
      version) and shows it as ready: "Install Update" installs it

  Scenario: updates-S30 The release key, and a test key for local feeds only
    Then the key every release copy carries is the owner's update key (feed::FEED_PUBLIC_KEY_BASE64, the Sparkle key of D-058)
    And COLIMA_DESK_UPDATE_TEST_KEY=<base64 public key> replaces it only when the feed is on this computer (a folder, http://127.0.0.1,
      http://localhost): an end-to-end run signs a local feed with a key it made
    And a public feed is always checked with the release key, whatever the variable says, and a variable that is not a 32-byte base64 key
      is ignored
    And Scripts/sign-feed.py (--seed-file <file> <feed.json>..., --check --public <key>) writes and checks the .sig of releases.<os>-<channel>.json
      and linux-packages.<channel>.json in the format of feed::sign_feed; it never prints the key

  Scenario: updates-S31 Velopack's start hook runs first
    Then main calls Velopack's start hook before anything else, before the window toolkit starts: in a copy that Velopack installed it
      finishes an install or update step (a downloaded package waiting is applied and the app restarts as the new version) and the app
      relaunched by an update starts as usual
    And in any other copy (cargo run, the tests, a .deb or .rpm, the AppImage run before it is installed) it finds nothing to do and the
      app starts exactly as without it
    And the hook is given the settings folder, to read the "Download updates automatically" switch before the window toolkit starts (S32)

  Scenario: updates-S32 A downloaded update waits for the person unless installs are automatic
    Given a Velopack copy with an update downloaded in an earlier run (Later, Remind Me Later, Esc or the close button of the Ready to
      Install screen, or a quit)
    When the app starts
    Then with "Download updates automatically" on, the start hook applies the waiting package and the app restarts as the new version
      (Sparkle's rule: it installs on quit when automatic installs are on)
    And with it off, the hook applies nothing: the app starts as the old version and the update shows as Ready to Install, and nothing
      is installed until the person presses Install and Relaunch (Sparkle asks before it installs an update the person did not
      accept for automatic installs)
    And the reason is the person's choice: Remind Me Later and Later must mean "not now", and an update the person put off must not
      come back as a surprise new version at the next start (Velopack applies any waiting package at the start by itself, so the hook
      turns that off, `set_auto_apply_on_startup(false)`, when the switch is off; its own `Update` steps of an install still run)

  Scenario: updates-S33 Packages wait in a folder of the user's own, and are checked again before they are applied
    Given an AppImage or a Mac .app that downloaded an update (the package waits for Install, quitting or the next start)
    Then on Linux the packages go to $XDG_CACHE_HOME/colima-desk/velopack/packages (else ~/.cache/colima-desk/velopack/packages), not to
      Velopack's default /var/tmp/velopack/<id>/packages, which every user of the computer can write in (`UpdateNix` and the start hook are
      given this folder; the Mac keeps Velopack's ~/Library/Caches/velopack/<id>/packages, which is the user's own)
    And every folder this app makes on the way is mode 0700, and each is checked with symlink_metadata (a link is never followed): it must
      be a real folder, owned by the user that runs the app, and closed to group and others (the Mac's folder: not writable by group or
      others); the cache base itself (~/.cache) must be the user's and not writable by others
    And a folder that is not (somebody else made it first, mode 0777 or 0770, a link, another owner) is refused: updates are off with
      "Updates are off because Colima Desk has no folder of its own to keep them in…", nothing is written to it and nothing in it is
      applied; in the same way a .deb/.rpm cache folder (~/.cache/colima-desk/updates) that is not the user's own is refused, and with
      neither XDG_CACHE_HOME nor HOME there is no folder at all (updates off, never /tmp)
    And when a package has downloaded, the signed feed file it came from is saved beside it (colima-desk-pin.json: the feed bytes, their
      signature, the version); before the package is applied (Install and Relaunch, quitting, the start hook) the feed is verified again
      (the release key, or the test key of a local feed) and the package must be a regular file, not a link, with the size and SHA-256
      of that feed's full entry for the pinned version; only the file that entry names is applied, never "the newest file in the folder"
    And a package that does not match (swapped after the download, planted by someone else, no pin, a pin that does not verify), a
      partial file and any other package in the folder are deleted and never applied; the person sees "The downloaded update is damaged"
      on Install, and at the start the app simply starts as the version it is
    And a download writes its file as a new file that does not follow a link: a link planted at the .partial or the package name is
      removed and replaced, never written through
    And if no safe folder exists for an AppImage the start hook does nothing at all (it never falls back to Velopack's shared folder)

  Scenario: updates-S34 Where the AppImage that is published comes from
    Then the AppImage a release publishes, Colima-Desk-<version>-Linux-x86_64.AppImage, is the one `vpk pack` makes (it carries
      usr/bin/UpdateNix and usr/bin/sq.version, so it updates itself); there is no second AppImage made by appimagetool, which could not
      update itself, and Scripts/package-linux.sh stops when vpk is missing
    And its Velopack feed and packages are in <out>/velopack (releases.linux-<channel>.json, the full .nupkg), the AppImage is beside the
      .deb and .rpm
    And packaging/test/run.sh runs that file with --appimage-extract-and-run (the vpk runtime has it, no FUSE needed) and requires
      "APPIMAGE UPDATES ITSELF" besides the window drawn, and packaging/test/update-appimage.sh installs that same file
```

## The check, step by step

1. `Updater::due(now)`: automatic checks on, the copy can update, and the last check is older than a day (or never).
2. `check`: read the signed feed of the channel (`updates-S12`), pick the newest full release; newer than the installed version
   means "available" (a delta chain is used by Velopack when the older package is still in its folder).
3. If "Download updates automatically" is on, download straight away (`Downloading`, then `Ready`); the progress is 0 to 100.
4. `Ready` shows "Install Update". Pressing it applies and relaunches (`updates-S09`); quitting applies without relaunching when the
   download switch is on.
   `check` while an update is `Ready` reads the feed too: a newer release replaces the ready one (the package is deleted).
5. Every step reports through `UpdateStatus` (the state, the current version, the available version and its notes, the last check),
   which the pages show; a failure is a `DeskError` and leaves the state at `Failed` with the sentence.

## The Mac package

`Scripts/package-mac.sh --velopack` (without it the script makes the ad hoc signed `.app` only, unchanged). The facts:

| fact | value |
|---|---|
| `vpk` | the version of the `velopack` crate in `Cargo.lock` (1.3.39-g8d2844f today; the script refuses another): `UpdateMac` is the same version as the code that calls it, and the package format must match. Needs the .NET 8 SDK |
| package id | `cx.castle.colima-desk.app`, the bundle id (vpk takes it as is, `packId`); the id is in `sq.version`, in the file names and in the feed |
| version | the `--version` of the script (semver, `0.3.1` or `0.3.1-beta.1`); `Info.plist` keeps `CFBundleShortVersionString` (numbers only) and `DeskVersion` (the whole version) |
| main executable | `ColimaDesk` (the bundle's `CFBundleExecutable`; `sq.version` says `Contents/MacOS/ColimaDesk`) |
| channel | `osx-stable` (`--channel`; `osx-beta` for the beta): each system has its own Velopack channel, so the Mac and the AppImage feeds can sit in one GitHub release. The files carry it: `<id>-<version>-osx-stable-full.nupkg`, `releases.osx-stable.json`, `assets.osx-stable.json`, `RELEASES-osx-stable`, `<id>-osx-stable-Portable.zip` |
| the app | the same `Info.plist`, bundle id, icon and minimum macOS (14.0) as the plain `.app`; vpk adds `Contents/MacOS/UpdateMac` and `sq.version` (in `Contents/MacOS` and `Contents/Resources`) |
| signing | ad hoc by default; `--sign-identity` (Developer ID Application), `--install-identity` (for the Setup `.pkg`), `--notary-profile` and `--keychain` go to vpk. vpk signs the app and `UpdateMac` with the same identity, the hardened runtime and no entitlements (`packaging/mac/ColimaDesk.entitlements` is empty; vpk's default would add JIT and library validation off) |
| outputs | in `<out>/velopack`: the disk image `Colima-Desk-<version>-macOS-Apple-silicon.dmg` (made from the app inside the Portable zip, with an Applications shortcut), the full `.nupkg`, the delta `.nupkg` when `--previous <older velopack folder>` is given, the feed, `assets.<channel>.json`, the Portable zip (the Sparkle hand-over enclosure, updates-S14) and the Setup `.pkg` (`--no-pkg` skips it) |
| the feed | `releases.<channel>.json` lists every package in the folder with `FileName`, `SHA1`, `SHA256` and `Size`; the release job signs its bytes with the update key (updates-S12) and uploads it with the packages |
| not done by the script | signing, notarizing and stapling the disk image (the release script does that), signing the feed, uploading |

`packaging/test/mac-velopack-pack.sh` packs two test versions and checks all of this on a Mac, with an ad hoc signature and no network.

## The hand-over from Sparkle, in detail (updates-S14)

The Swift app's `SUFeedURL` is `https://colima-desk.github.io/updates/appcast.xml`. The last Swift release adds one `<item>`:

- `sparkle:version` and `sparkle:shortVersionString`: the first Rust build (0.3.0), higher than the last Swift build's number
- `enclosure url`: a zip of the `.app` from `vpk pack` (the Portable zip; it holds `Contents/MacOS/UpdateMac` and `sq.version`)
- `sparkle:edSignature` and `length`: from Sparkle's `sign_update` with the existing private key (the release job, REL-006)
- `sparkle:minimumSystemVersion`: the same as the Swift app's
- release notes: "Colima Desk 0.3 is rebuilt in Rust, for the Mac and Linux. Your machines, containers and update choices stay as they
  are; look over Settings once, as its other choices start from their defaults." (Only the two Sparkle switches are read from the Swift
  app's preferences file, `apps/colima_desk/src/updates.rs`; its other preferences are not imported.)

`desk_update::handover` writes this item (`SparkleItem::to_xml`) and checks an `appcast.xml` for it (`check_appcast`), so the release
job and its test use one source. The bundle id of the Rust Mac app is the Swift app's, so Sparkle replaces the app in place.

## The .deb and .rpm path, step by step (updates-S25 to S29)

1. `velopack_factory` picks the engine: Velopack's own locator finds the install (the AppImage, the Mac `.app`); else `SystemInstall`
   reads `install-kind` and checks that the running program is `/usr/bin/colima-desk`; else `NotInstalled`.
2. `check`: read `linux-packages.<channel>.json` and its `.sig` (`SignedFeedSource::fetch_signed`, the one signature check of both
   feeds), compare `version` with the installed one, keep the verified bytes.
3. `download`: the `deb` or `rpm` entry into `~/.cache/colima-desk/updates/<file>.partial`, size and SHA-256, rename, save the list and
   its signature as `pending.json` and `pending.json.sig`. `pending()` (at launch) re-verifies that list: nothing in the cache is trusted
   without the key.
4. `apply(restart)`: check list and file again, then `pkexec apt-get install -y <file>` or `pkexec dnf install -y <file>`
   (`DEBIAN_FRONTEND=noninteractive`; directly when root). Exit codes 126 and 127 of pkexec are "the person said no". Then
   `/usr/bin/colima-desk` is started by a shell that waits for this process to end. `apply(restart = false)` (quitting) does nothing.

The cache file is user-writable, so the check just before the install (and the size/SHA-256 of the signed list) is what keeps a swapped
file out; a program of the same user that can write the cache could also change the app itself, so no stronger promise is made.

## Not here

Signing and notarizing the Rust Mac app (REL-007) and the release job (REL-005) are phase X. The Settings page, the menu items and the
About page belong to their own jobs; they call `Updates`.
