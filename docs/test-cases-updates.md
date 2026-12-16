# Test cases: updates

Two parts: the Rust app (`desk_update`, the `CASE-UPDR` rows, first) and the frozen Swift app (Sparkle 2, T10, the `CASE-UPD` rows, second).

## Rust app: Velopack, `desk_update`

Folders: `crates/desk_update/src/*.rs` (unit tests), `crates/desk_update/tests/` (the local-feed update). Test names start with the case id
(`case_updr_<nn>_`); the spec is [spec-updates.md](spec-updates.md). The local-feed cases (UPDR-13, UPDR-14, UPDR-19) pack two real Velopack
packages (0.3.0-a and 0.3.0-b), publish them in a temp folder and, for the http case, on 127.0.0.1, and drive the real `velopack` crate
(feed, download, checksum, apply arguments). The applier is a small stand-in script for Velopack's own `Update` binary (`UpdateMac`, `UpdateNix`; it comes out of `vpk pack`, which was not available on the build Mac): it unzips `lib/app` of the package and swaps it in for the app, as `Update apply` does, and the tests print that. The real `Update` binary is the phase M proof (Linux AppImage and the packed Mac app). Nothing here touches Docker, Kubernetes, Colima or the owner's
home: every path is a temp folder.

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-UPDR-01 | updates-S03 | updates.json: defaults, round trip, a write only on a change, a damaged file falls back to the defaults | P1 | `case_updr_01_settings_file` |
| CASE-UPDR-02 | updates-S03 | "Last checked": Never, Today at, Yesterday at, a date | P2 | `case_updr_02_last_checked_words` |
| CASE-UPDR-03 | updates-S11 | The feed address: https, loopback http and a folder are accepted; other http, empty hosts and junk are refused | P0 | `case_updr_03_feed_address` |
| CASE-UPDR-04 | updates-S10 | The feed file of a channel and the channel words | P1 | `case_updr_04_channels` |
| CASE-UPDR-05 | updates-S04 | When a check is due: never, a day, less than a day, switched off, cannot update | P1 | `case_updr_05_due_schedule` |
| CASE-UPDR-06 | updates-S05, S08 | A copy that cannot update: no request, nothing written, the reason in the status; the test binary is not an installed app | P0 | `case_updr_06_a_copy_that_cannot_update`, `case_updr_06_the_test_binary_is_not_an_installed_app` |
| CASE-UPDR-07 | updates-S01 | A check ends up to date, available (with notes) or failed, and keeps the state | P0 | `case_updr_07_check_states` |
| CASE-UPDR-08 | updates-S09, S04 | Download with progress to Ready; automatic downloads start it on their own, off they do not | P1 | `case_updr_08_download` |
| CASE-UPDR-09 | updates-S09 | Install Update applies and relaunches; quitting applies without relaunching, only with downloads on and only when Ready | P0 | `case_updr_09_install_and_quit` |
| CASE-UPDR-10 | updates-S13 | Every failure is one plain sentence without a trailing period and a hint; a failed check keeps the last good check time | P1 | `case_updr_10_errors_in_plain_words` |
| CASE-UPDR-11 | updates-S12, S07 | The feed signature: good passes; tampered, wrong key, missing and malformed are refused; on a real feed folder too, and a package name that leaves the folder | P0 | `case_updr_11_feed_signature`, `case_updr_11_feed_signature_on_the_wire` |
| CASE-UPDR-12 | updates-S07 | A package changed by one byte is refused by the checksum and deleted | P0 | `case_updr_12_damaged_package` |
| CASE-UPDR-13 | updates-S06, S09 | 0.3.0-a finds 0.3.0-b in a local folder feed, downloads, applies and the installed version reads 0.3.0-b | P0 | `case_updr_13_local_folder_update` |
| CASE-UPDR-14 | updates-S06, S08, S12 | The same over http on 127.0.0.1 with a signed feed; the request carries only the user agent | P0 | `case_updr_14_local_http_update` |
| CASE-UPDR-15 | updates-S14 | The Sparkle hand-over item: the XML, the checks on an appcast (higher build, signature, length, bundle zip) | P0 | `case_updr_15_sparkle_hand_over` |
| CASE-UPDR-16 | updates-S15 | A first run takes the two Sparkle switches over; a later run never does | P2 | `case_updr_16_seed_from_sparkle`, `case_updr_16_first_run_takes_the_sparkle_switches` |
| CASE-UPDR-17 | updates-S01, S02, S03, S09 | The async client over a fake backend: status, check, download, install, the status stream, the switches | P0 | `case_updr_17_async_client` |
| CASE-UPDR-18 | updates-S05, S11 | A refused feed address changes nothing; the release copy needs a real key, a test copy only a local feed | P0 | `case_updr_18_who_updates_itself` |
| CASE-UPDR-19 | updates-S10 | A beta installed is never replaced by an older stable (no downgrade) | P1 | `case_updr_19_no_downgrade` |
| CASE-UPDR-20 | updates-S16 | The fake client for the pages: scripted states, deterministic, no I/O | P2 | `case_updr_20_fake_client` |
| CASE-UPDR-21 | updates-S15 | The app reads the Swift app's two Sparkle switches from its preferences file on the Mac (`plutil`, read only); `true`/`false`/`1`/`0` are booleans, anything else is unknown | P2 | `case_updr_21_the_swift_apps_sparkle_switches_read_as_booleans` |

Spike S6 (REL-001): the 0.3.0-a to 0.3.0-b proof on this Mac is UPDR-13 and UPDR-14; the Linux AppImage proof runs in phase M with the
same tests and the real `Update` binary.

## Swift app: Sparkle 2 (frozen)

Folders: FeatureSettingsTests, ColimaDeskTests

Test names start with the case id (`CASE_UPD_<nn>_`); the spec is `docs/spec-updates.md`. The whole path (build N and N+1 with a test
key, a local signed feed, Check for Updates… and Install Update by Accessibility, a tampered disk image refused) is
`Scripts/tests/sparkle-update.sh` (needs Accessibility; never part of the gate: it builds the app twice and uses the network only on
127.0.0.1).

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-UPD-01 | updates-S03 | The Updates rows read the updater: switches, version, last check | P1 | `CASE_UPD_01_rowsReadTheUpdater`, surfaces `settings.general-updates`, `settings.general-updates-off` |
| CASE-UPD-02 | updates-S03 | The two switches change Sparkle's own settings, and only on a change | P1 | `CASE_UPD_02_switchesAreSparkles` |
| CASE-UPD-03 | updates-S05 | A copy that cannot update changes nothing and says why | P1 | `CASE_UPD_03_aCopyThatCannotUpdateChangesNothing` |
| CASE-UPD-04 | updates-S03 | Settings' Check for Updates… asks the updater, then reads the last check | P1 | `CASE_UPD_04_checkForUpdatesAsksTheUpdater` |
| CASE-UPD-05 | updates-S03 | "Last checked": Never, Today at, Yesterday at, a date | P2 | `CASE_UPD_05_lastCheckedWords` |
| CASE-UPD-06 | updates-S05, S08 | Who updates itself: the release id with a real key; never the placeholder, a test copy on the public feed, or a bare run | P0 | `CASE_UPD_06_whoUpdatesItself` |
| CASE-UPD-07 | updates-S04 | The feed is the one constant; the placeholder is 32 bytes | P1 | `CASE_UPD_07_feedIsTheOneConstant` |
| CASE-UPD-08 | updates-S01 | The app menu's Check for Updates… calls the updater | P1 | `CASE_UPD_08_appMenuCheckForUpdates` |
| CASE-UPD-09 | updates-S06 | Build N from its disk image finds N+1 in a local signed feed, shows the notes, installs, relaunches as N+1 | P0 | `Scripts/tests/sparkle-update.sh` (part B) |
| CASE-UPD-10 | updates-S07 | A disk image changed after signing is refused; N keeps running | P0 | `Scripts/tests/sparkle-update.sh` (part C) |
| CASE-UPD-11 | updates-S02 | The menu bar's Check for Updates… | P1 | the menu bar job's test (it calls `UpdatesClient.checkForUpdates`) |
