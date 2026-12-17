# Spec: updates (Velopack in the Rust app; Sparkle in the frozen Swift app)

Version 0.3. Colima Desk updates itself. The behaviour the person sees is the one the Swift app has had since 0.2 (check once a day and on
request, release notes, "Install Update", two switches in Settings); what changes is the machinery:

| | Swift app 0.2.x (frozen, no new features) | Rust app 0.3 |
|---|---|---|
| updater | Sparkle 2.10.1 (`Sources/ColimaDesk/Updates.swift`) | Velopack (`velopack` crate 1.3.39, MIT), wrapped by the crate `desk_update` |
| systems | the Mac | the Mac `.app` and the Linux AppImage; `.deb` and `.rpm` update through the package manager |
| feed | `appcast.xml` (EdDSA signed) | `releases.<channel>.json` next to the packages, signed with Ed25519 (updates-S12) |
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
- The Mac package: `Scripts/package-mac.sh --velopack` builds the `.app` as it always has, then runs `vpk pack` (osx) on it, so the
  app carries `UpdateMac` and `sq.version`, and writes the full and delta `.nupkg`, the feed and the disk image ([the Mac package](#the-mac-package)).
  The release Mac (ops `release/sign-release.sh`) passes its Developer ID and notary profile to the same script.

## Facts

| fact | value |
|---|---|
| default feed | `https://github.com/manlybeachlabs/colima-desk/releases/latest/download` (`feed::DEFAULT_FEED_URL`, the one place it is written); the feed file is `<feed>/releases.<channel>.json`, packages are `<feed>/<FileName>` |
| channel | `stable` (default) or `beta` (`Channel`); the feed file of the channel is read, so a beta never reaches a stable person |
| settings file | `updates.json` in the app's config folder (the caller of `desk_update` gives the folder; the file is written atomically): `automatic_checks` (true), `automatic_downloads` (true), `channel`, `feed_url` (none: the default), `last_checked` |
| check interval | 86400 seconds (once a day); also once at launch when the last check is older than that |
| signature | Ed25519 over the bytes of `releases.<channel>.json`, in `releases.<channel>.json.sig` (base64 of the 64 raw bytes); the public key is `feed::FEED_PUBLIC_KEY_BASE64` (a placeholder of 32 zero bytes until the owner's release setup makes the key) |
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
    Given a copy that is not an installed Velopack app (cargo run, the tests, a .deb or .rpm install), a copy with the placeholder key,
      or a test copy that points at the public feed
    Then the updater never starts: no request, nothing written to updates.json
    And Check for Updates… says "Updates are off" with the reason ("This copy of Colima Desk does not update itself", or "Update it
      with your package manager" for a .deb or .rpm), and the Settings switches are off and dimmed with the reason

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
    Then the feed file releases.beta.json is read; a version of the beta channel that is newer than the installed one is offered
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
    And a test feed (updates-S08) is checked with a test key the test passes in, never with the release key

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

## The Mac package

`Scripts/package-mac.sh --velopack` (without it the script makes the ad hoc signed `.app` only, unchanged). The facts:

| fact | value |
|---|---|
| `vpk` | the version of the `velopack` crate in `Cargo.lock` (1.3.39-g8d2844f today; the script refuses another): `UpdateMac` is the same version as the code that calls it, and the package format must match. Needs the .NET 8 SDK |
| package id | `cx.castle.colima-desk.app`, the bundle id (vpk takes it as is, `packId`); the id is in `sq.version`, in the file names and in the feed |
| version | the `--version` of the script (semver, `0.3.1` or `0.3.1-beta.1`); `Info.plist` keeps `CFBundleShortVersionString` (numbers only) and `DeskVersion` (the whole version) |
| main executable | `ColimaDesk` (the bundle's `CFBundleExecutable`; `sq.version` says `Contents/MacOS/ColimaDesk`) |
| channel | `osx-stable` (`--channel`; `osx-beta` for the beta): each system has its own Velopack channel, so the Mac and the AppImage feeds can sit in one GitHub release. The files carry it: `<id>-<version>-osx-stable-full.nupkg`, `releases.osx-stable.json`, `assets.osx-stable.json`, `RELEASES-osx-stable`, `<id>-osx-stable-Portable.zip` |
| the app | the same `Info.plist`, bundle id, icon and minimum macOS (26.0) as the plain `.app`; vpk adds `Contents/MacOS/UpdateMac` and `sq.version` (in `Contents/MacOS` and `Contents/Resources`) |
| signing | ad hoc by default; `--sign-identity` (Developer ID Application), `--install-identity` (for the Setup `.pkg`), `--notary-profile` and `--keychain` go to vpk. vpk signs the app and `UpdateMac` with the same identity, the hardened runtime and no entitlements (`packaging/mac/ColimaDesk.entitlements` is empty; vpk's default would add JIT and library validation off) |
| outputs | in `<out>/velopack`: the disk image `Colima-Desk-<version>.dmg` (made from the app inside the Portable zip, with an Applications shortcut), the full `.nupkg`, the delta `.nupkg` when `--previous <older velopack folder>` is given, the feed, `assets.<channel>.json`, the Portable zip (the Sparkle hand-over enclosure, updates-S14) and the Setup `.pkg` (`--no-pkg` skips it) |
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

## Not here

Signing and notarizing the Rust Mac app (REL-007) and the release job (REL-005) are phase X. The Settings page, the menu items and the
About page belong to their own jobs; they call `Updates`.
