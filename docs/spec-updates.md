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
- The pages (Settings > General > Updates, the app menu, the menu bar, the About page) only show `UpdateStatus` and call `Updates`.
- Velopack's own work: the `Update` binary that sits next to the app (`UpdateMac` in `Contents/MacOS` on the Mac; inside the AppImage on
  Linux) extracts the new package and swaps it in. The crate `velopack` talks to it. `vpk pack` (CI, REL-005) makes the packages.

## Facts

| fact | value |
|---|---|
| default feed | `https://github.com/manlybeachlabs/colima-desk/releases/latest/download` (`feed::DEFAULT_FEED_URL`, the one place it is written); the feed file is `<feed>/releases.<os>-<channel>.json`, packages are `<feed>/<FileName>` |
| channel | `stable` (default) or `beta` (`Channel`, what Settings shows); the Velopack channel a copy reads is `<os>-<channel>` with os `osx` on the Mac and `linux` on Linux (`Channel::velopack_name`: `osx-stable`, `osx-beta`, `linux-stable`, `linux-beta`), so the Mac and Linux feeds sit in one GitHub release without colliding (`releases.osx-stable.json`, `releases.linux-stable.json`, each with its `.sig`; `vpk pack --channel linux-stable`); the feed file of the channel is read, so a beta never reaches a stable person |
| settings file | `updates.json` in the app's config folder (the caller of `desk_update` gives the folder; the file is written atomically): `automatic_checks` (true), `automatic_downloads` (true), `channel`, `feed_url` (none: the default), `last_checked` |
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
      (Installed when Colima Desk quits), "Update channel" (Stable, Beta), and "Colima Desk <version>" with "Last checked: Today at 09:12"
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
    Then the package is downloaded if it is not on disk yet (with progress, 0 to 100), then the app quits and relaunches as the new version
    And when "Download updates automatically" is on and the person does not press it, the downloaded update is applied when Colima Desk
      quits, without relaunching

  Scenario: updates-S10 Channels
    Given the Update channel is Stable (the default)
    When the person chooses Beta and checks
    Then the feed file releases.<os>-beta.json is read; a version of the beta channel that is newer than the installed one is offered
    And choosing Stable again never downgrades the installed version: it waits for the next stable version that is newer

  Scenario: updates-S11 The feed address
    Given Settings > General > Updates > Advanced > Feed address (an empty field means the default)
    Then an https address, a loopback address (http://127.0.0.1:<port>, http://localhost) or a folder on this computer is accepted
    And any other http address is refused with "The update feed must use https" and nothing is written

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
    Then the updater writes only updates.json, Velopack's package folder (~/Library/Caches/velopack/<id>/packages on the Mac,
      /var/tmp/velopack/<id>/packages on Linux), the .deb/.rpm cache folder (~/.cache/colima-desk/updates, mode 0700) and the app itself (through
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
      "available" with the notes of the list; the same or an older version is "up to date"
    And the entry for this system (deb or rpm) must be a plain file name ending .deb or .rpm: a name with a folder, a drive or a
      query is refused

  Scenario: updates-S27 The package download is checked, and a damaged one deleted
    When the package of the new version downloads (with progress, 0 to 100) into ~/.cache/colima-desk/updates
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
```

## The check, step by step

1. `Updater::due(now)`: automatic checks on, the copy can update, and the last check is older than a day (or never).
2. `check`: read the signed feed of the channel (`updates-S12`), pick the newest full release; newer than the installed version
   means "available" (a delta chain is used by Velopack when the older package is still in its folder).
3. If "Download updates automatically" is on, download straight away (`Downloading`, then `Ready`); the progress is 0 to 100.
4. `Ready` shows "Install Update". Pressing it applies and relaunches (`updates-S09`); quitting applies without relaunching when the
   download switch is on.
5. Every step reports through `UpdateStatus` (the state, the current version, the available version and its notes, the last check),
   which the pages show; a failure is a `DeskError` and leaves the state at `Failed` with the sentence.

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
