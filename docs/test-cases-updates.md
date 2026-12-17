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
| CASE-UPDR-04 | updates-S10 | The feed file of a channel (`releases.<os>-<channel>.json`, `linux-stable` and `osx-stable`) and the channel words | P1 | `case_updr_04_channels` |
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
| CASE-UPDR-33 | updates-S30, S12 | The release key is the owner's update key; the test key replaces it for a folder, 127.0.0.1 and localhost feeds only, never for a public feed; a junk variable is ignored | P0 | `case_updr_33_test_key_only_for_a_local_feed`, `case_updr_11_feed_signature` |
| CASE-UPDR-34 | updates-S26, S12, S07 | The signed package list: newer is available with notes (deb and rpm entries, pre-releases in order), same or older is up to date; a changed list, another key's signature and a missing signature are refused; an entry that leaves the folder is refused | P0 | `case_updr_34_the_signed_package_list_is_checked`, `case_updr_34_a_list_entry_cannot_leave_the_folder` |
| CASE-UPDR-35 | updates-S27, S07 | The package download: size and SHA-256 of the signed list; a changed byte or a short file is refused and nothing is left in the cache | P0 | `case_updr_35_the_package_download_is_checked_and_a_damaged_one_deleted` |
| CASE-UPDR-36 | updates-S28, S29 | Install Update hands the cached file to `apt-get`/`dnf` and relaunches; quitting installs nothing; a cancelled prompt, no pkexec and a failing package manager are plain errors that keep the package; a file swapped in the cache or a forged saved list is not installed | P0 | `case_updr_36_apply_installs_checks_again_and_relaunches`, `case_updr_36_a_cancelled_prompt_keeps_everything_and_can_be_tried_again`, `case_updr_36_a_package_swapped_in_the_cache_is_not_installed` |
| CASE-UPDR-37 | updates-S25 | Which copy is a system package: the `install-kind` word and the program the package installed; a build-folder program, no file and another word are not | P0 | `case_updr_37_which_copy_is_a_system_package` |
| CASE-UPDR-38 | updates-S30, S12 | `Scripts/sign-feed.py` and the app agree, both ways, with both engines (`cryptography` and pure python); a 64-byte key file is seed then public key; the seed is never printed | P0 | `case_updr_38_the_sign_feed_script_and_the_app_agree`, `case_updr_38_a_64_byte_key_file_is_seed_then_public_key` |
| CASE-UPDR-39 | updates-S06, S07, S12, S31 | AppImage 0.3.1-test.1 finds, downloads and installs 0.3.1-test.2 from a local signed feed and the relaunched process is test.2; a damaged package and a feed signed with another key are refused and test.1 keeps running | P0 | `packaging/test/update-appimage.sh` (needs vpk, appimagetool, Xvfb; never part of the gate) |
| CASE-UPDR-40 | updates-S25 to S28 | A .deb 0.3.1-test.1 in a throw-away ubuntu:24.04 container (root) updates to test.2 from a local signed list: `dpkg -s colima-desk` reads test.2; a damaged .deb and a wrong signature are refused | P0 | `packaging/test/update-deb.sh` (needs docker; never part of the gate) |
| CASE-UPDR-41 | updates-S25 to S28 | The same for the .rpm in a throw-away fedora container (`rpm -q colima-desk`) | P1 | `packaging/test/update-rpm.sh` (needs docker; never part of the gate) |
| CASE-UPDR-42 | updates-S06, S07, S12, S31 | The Mac app (Velopack, ad hoc signed, its own pack id and a private HOME) 0.3.1-test.1 finds, downloads and installs 0.3.1-test.2 from a local signed feed: the app in the private folder is test.2 (`sq.version`, Info.plist), the relaunched process is test.2, `codesign --verify --deep --strict` still passes; the start hook applies a waiting download at the next start and leaves a copy outside Velopack alone; a damaged package and a feed signed with another key are refused and test.1 keeps running | P0 | `packaging/test/update-mac.sh` (a Mac, needs vpk; opens the small fake-world window twice; never part of the gate) |
| CASE-UPDR-43 | updates-S19 | Cancel stops the transfer: Velopack's over http (a silent server is left at once, the partial file is deleted, the next download works) and a folder copy | P0 | `case_updr_43_cancel_stops_the_velopack_transfer_and_the_next_download_works`, `case_updr_43_cancel_stops_a_folder_copy_and_leaves_nothing` |
| CASE-UPDR-44 | updates-S19, S27 | Cancel stops the .deb/.rpm download halfway, leaves no partial file and the next download works | P0 | `case_updr_44_cancel_stops_the_deb_download_and_the_next_one_works` |
| CASE-UPDR-45 | updates-S19 | A .deb or .rpm copy that is not root reports `needs_admin`, so the window says the system will ask for the password; root, the AppImage and the Mac app do not | P1 | `case_updr_45_a_deb_or_rpm_copy_that_is_not_root_needs_the_admin_password` |
| CASE-UPDR-46 | updates-S31, S32 | A waiting update is applied at the start only when "Download updates automatically" is on; with it off the app starts as the old version and the update stays Ready; the plain start hook still applies (child process) | P0 | `case_updr_46_a_waiting_update_is_applied_at_the_start_only_when_downloads_are_automatic` |
| CASE-UPDR-47 | updates-S17 | Window size by state: every short screen is a small window as tall as its content, only found is 560 by 420; the drawn window follows its screen and keeps its top-left corner | P0 | `case_updr_47_every_short_screen_is_a_small_window_as_tall_as_its_content`, `case_updr_47_the_window_is_as_big_as_its_screen_and_keeps_its_corner` |
| CASE-UPDR-48 | updates-S25 | After `dpkg -r` and `rpm -e` nothing named colima-desk is left under /usr, /etc, /opt or /var/lib (no folder of ours, `/usr/share/colima-desk` included): `packaging/test/run.sh` prints `RESULT deb ubuntu:24.04: PASS` and `RESULT rpm fedora:40: PASS` only with the line `NO FOLDER LEFT` | P1 | `packaging/test/run.sh` (needs docker; never part of the gate) |

| CASE-UPDR-22 | updates-S18 | Skip and Remind: the rule of "quiet" (skipped version, a day), written to and read from updates.json | P0 | `case_updr_22_skip_and_remind_decide_when_an_automatic_check_is_quiet` |
| CASE-UPDR-23 | updates-S18, S21 | Skip This Version: automatic checks stay quiet for that version only, nothing is downloaded ahead of time, a manual check still finds it, a write only on a change | P0 | `case_updr_23_skip_this_version_quiets_automatic_checks_only` |
| CASE-UPDR-24 | updates-S18, S21 | Remind Me Later: quiet for exactly a day, then it speaks again; not downloaded ahead of time | P0 | `case_updr_24_remind_me_later_is_quiet_for_a_day` |
| CASE-UPDR-25 | updates-S19 | Cancel: the pages see the update offered again at once, the finished download is dropped, the next download works | P0 | `case_updr_25_cancel_goes_back_to_available_at_once` |
| CASE-UPDR-26 | updates-S24 | The scripted fake of the fake world: found, automatic check once, skip, download, install, failures, off; a paced download can be cancelled | P1 | `case_updr_26_the_scripted_fake_walks_every_state_of_the_window`, `case_updr_26_a_paced_fake_download_can_be_cancelled` |
| CASE-UPDR-27 | updates-S18 | The notes: headings, bullets, paragraphs, bold, code, links (http and https only, bare addresses, never a script), HTML made plain | P1 | `case_updr_27_notes_read_headings_bullets_and_paragraphs`, `case_updr_27_links_open_only_when_they_are_web_addresses`, `case_updr_27_html_notes_are_made_plain_when_there_is_no_markdown` |
| CASE-UPDR-28 | updates-S17 to S20, S23 | Every status has its screen; the words, buttons, Return and Esc of each; the sizes ("4.2 MB of 18.9 MB") | P0 | `case_updr_28_every_status_has_its_screen`, `case_updr_28_the_words_of_the_brief`, `case_updr_28_sizes_read_as_the_mac_says_them` |
| CASE-UPDR-29 | updates-S17 to S20 | The window over the fake updater (GPUI): found, Install, downloading, ready, Install and Relaunch quits; one window; manual check up to date and OK; error only when asked; off; a failed download and a failed apply | P0 | `case_updr_29_found_install_downloading_ready_and_one_window`, `case_updr_29_a_manual_check_ends_up_to_date_and_ok_closes`, `case_updr_29_a_failed_check_is_an_error_screen_only_when_asked_for`, `case_updr_29_a_copy_that_cannot_update_says_why`, `case_updr_29_a_failed_download_and_a_failed_apply_show_their_error` |
| CASE-UPDR-30 | updates-S18, S19, S21, S22 | Skip and Remind close the window and quiet the next automatic check; Cancel goes back to found; the box is the download switch; the announce rule and the tray's ready version | P0 | `case_updr_30_skip_closes_the_window_and_quiets_the_next_automatic_check`, `case_updr_30_remind_me_later_closes_the_window_and_is_quiet_for_a_day`, `case_updr_30_cancel_goes_back_to_found_and_the_box_is_the_download_switch`, `case_updr_30_the_tray_item_and_the_announce_rule` |
| CASE-UPDR-31 | updates-S22, menubar-S34, S38 | The menu bar panel's Check for Updates… asks the app for the window; "Update Ready: Install and Relaunch…" is the first row only while an update is ready and opens the window; the tray menu's item and action | P1 | `case_updr_31_check_for_updates_in_the_panel_asks_the_app_to_open_the_window`, `case_updr_31_an_update_that_is_ready_is_the_first_row_of_the_panel`, `case_updr_31_no_row_while_the_update_is_only_found` |
| CASE-UPDR-32 | updates-S17 to S24 | The UI flows on the fake world drive every screen by test id (real input on a private display): manual check to up to date (`updates-up-to-date`), found, Install, downloading, ready (`updates-found-install`), Cancel (`updates-cancel`), Skip (`updates-skip`), Remind, Esc and Return (`updates-remind`), error of a check (`updates-error`), error of a download (`updates-error-download`), updates off (`updates-off`), download first and open at ready (`updates-downloaded-first`), Install and Relaunch to "Installing…" (`updates-install-relaunch`), a failed install (`updates-error-apply`) | P0 | flows `Scripts/ui/rs-flows/updates-*.json` (`target/debug/castle_xrun run Scripts/ui/rs-flows/updates-*.json`) |

The window's pictures, every screen in light and dark: `castle_render --page update --state found|found-auto-download|found-long-notes|checking|downloading|ready|ready-admin|installing|up-to-date|error|error-download|off --appearance both` (`target/debug/castle_render`, built with `--features pictures`).

The tray's native menu (`desk_state::menubar`, `menubar-update-ready`): `menubar_s38_an_update_that_is_ready_is_the_first_item_and_opens_the_window` and `linux_s30_check_for_updates_opens_the_software_update_window` in `crates/desk_state/src/menubar.rs`.

Spike S6 (REL-001): the 0.3.0-a to 0.3.0-b proof on this Mac is UPDR-13 and UPDR-14. The Linux proofs with the real `Update` binary
(`UpdateNix`) and the real package managers are UPDR-39 to UPDR-41: `packaging/test/update-appimage.sh`,
`update-deb.sh`, `update-rpm.sh` (each builds the two test versions with `Scripts/package-linux.sh` when they are not built yet, then drives `colima_desk --update-selftest check|install`, which runs Settings' Check for Updates… and the window's Install Update
through `desk_update::Updates` against a local feed; it refuses any feed that is not on this computer). The window's pictures of every state, light and dark (the size of each is the size of its screen, UPDR-47): `castle_render --page update --state <found|found-auto-download|found-long-notes|checking|downloading|ready|ready-admin|installing|up-to-date|error|error-download|off> --appearance both --world busy-20 --out tmp/snaps-update`. The Mac proof is UPDR-42, `packaging/test/update-mac.sh`: the same with the Mac `.app`; the applier starts the new version through `open`, which does not hand over stdout, so the selftest also appends its line to the file named by `COLIMA_DESK_UPDATE_SELFTEST_OUT` when that is set.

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
