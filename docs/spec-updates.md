# Spec: updates (Sparkle 2, T10)

Colima Desk updates itself with Sparkle 2 (MIT, pinned `exact: 2.10.1` in `Package.swift`). The updater lives in the app target
(`Sources/ColimaDesk/Updates.swift`: `AppUpdater`, `UpdateFeed`, `UpdateSettings`); the features reach it through the DeskKit
dependency `UpdatesClient` (`Sources/DeskKit/Clients/UpdatesClient.swift`, words in `UpdatesWords`). Ids `updates-S01` to `updates-S08`.

The facts are in Info.plist, written by `Scripts/build-app.sh`:

| key | value |
|---|---|
| `SUFeedURL` | `https://colima-desk.github.io/updates/appcast.xml` (`UpdateFeed.releaseURL`, the one place it is written) |
| `SUPublicEDKey` | `Resources/sparkle-public-key.txt` (until the owner's release setup makes the key: a placeholder of 32 zero bytes) |
| `SUEnableAutomaticChecks` | YES for the release id; NO for a test or debug copy unless its feed is a local test feed |
| `SUScheduledCheckInterval` | 86400 (once a day) |
| `SUAutomaticallyUpdate`, `SUAllowsAutomaticUpdates` | YES (download in the background, install when the app quits; the person can switch it off) |
| `SUEnableSystemProfiling` | NO |
| `SURequireSignedFeed`, `SUVerifyUpdateBeforeExtraction` | YES (the feed and the disk image must carry a valid EdDSA signature) |

The bundle: `Contents/Frameworks/Sparkle.framework` (rpath `@executable_path/../Frameworks`), without its XPC services (the app is
not sandboxed), its licence in `Contents/Resources/Sparkle-LICENSE.txt`. Signed inside out, never `--deep`:
`Sparkle.framework/Versions/B/Autoupdate`, `Sparkle.framework/Versions/B/Updater.app`, `Sparkle.framework`, then the app (ad hoc in
`build-app.sh`; the release script signs in the same order with the Developer ID and the hardened runtime). `Contents/MacOS` holds only
`ColimaDesk`: the internal `cdesk` tool is not shipped ([cdesk.md](cdesk.md)), and `build-app.sh` fails if it is there.

```gherkin
Feature: Updates

  Scenario: updates-S01 Check for Updates… in the app menu
    When the person chooses Colima Desk > Check for Updates… (right after About Colima Desk)
    Then Sparkle's window says the app is up to date, shows the newer version with its notes, or says what went wrong

  Scenario: updates-S02 Check for Updates… in the menu bar
    When the person chooses Check for Updates… in the menu bar menu
    Then the same happens as updates-S01 (the menu bar feature calls UpdatesClient.checkForUpdates)

  Scenario: updates-S03 Settings > General > Updates
    Then the General pane has an "Updates" group: "Check for updates automatically" (Once a day), "Download updates automatically"
      (Installed when Colima Desk quits), and "Colima Desk <version> (<build>)" with "Last checked: Today at 09:12" (or Never)
      and a Check for Updates… button
    And both switches are Sparkle's own settings: a change is kept by Sparkle in the app's preferences
    And "Download updates automatically" is dimmed while automatic checks are off

  Scenario: updates-S04 On by default, once a day
    Given a release build (the id cx.castle.colima-desk.app) with the real key
    Then it checks once a day without asking and downloads a newer version in the background

  Scenario: updates-S05 A copy that cannot update says so
    Given a copy with the placeholder key, a test copy on the public feed, or a run outside an app bundle (swift run, the tests)
    Then Sparkle never starts: no request, nothing written to the app's preferences
    And Check for Updates… shows "Updates are off" with the reason, and the Settings switches are off and dimmed with the reason

  Scenario: updates-S06 An older build finds, installs and relaunches as the newer one
    Given build N installed from its disk image and a feed that offers N+1, both signed with the key whose public half N carries
    When the person chooses Check for Updates… and presses Install Update
    Then the window shows N+1's notes, the app quits, N+1 replaces it in place and starts; About reads N+1's version

  Scenario: updates-S07 A wrong signature is refused
    Given a feed whose disk image was changed after it was signed (one byte), or a feed signed with another key
    When the person checks for updates and installs
    Then Sparkle refuses the update (an error, no install) and the running version stays

  Scenario: updates-S08 No network from tests
    Then no test, smoke or live run contacts the public feed: a test copy checks only a local test feed (http://127.0.0.1)
```
