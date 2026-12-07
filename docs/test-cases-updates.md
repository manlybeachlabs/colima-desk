# Test cases: updates (Sparkle 2, T10)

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
