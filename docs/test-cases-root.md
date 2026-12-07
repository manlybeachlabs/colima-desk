# Test cases: app root (Launch)

Folders: ColimaDeskTests

Test names start with the case id (`CASE_ROOT_<nn>_`). The root composes the shell, first run, the menu bar and Settings; these cases cover what crosses them.

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-ROOT-01 | settings-S18 | First run's Customize… opens the Machines page with the sheet named default (route `new?name=default`, D-037); the first machine is made docker's target | P0 | `CASE_ROOT_01_firstRunCreateOpensSheet` |
| CASE-ROOT-02 | shell-S20 | The menu bar's Settings…, the sidebar row and Command comma open the Settings window (D-033), also while first run shows; the main window keeps its page | P0 | `CASE_ROOT_02_settingsRequestDuringFirstRun` |
| CASE-ROOT-03 | menubar-S17 | Quit with a machine running asks in the main window | P0 | `CASE_ROOT_03_quitAsksInTheWindow` |
| CASE-ROOT-04 | menubar-S17 | Quit with the box ticked stops the machines first | P0 | `CASE_ROOT_04_quitStopsMachinesFirst` |
| CASE-ROOT-50 | menubar-S36 | A saved Stop the machines fronts the window with the question stopping, then quits; Keep them running quits at once | P0 | `CASE_ROOT_50_savedQuitChoice` |
| CASE-ROOT-05 | menubar-S19 | The window count drives the Dock policy | P1 | `CASE_ROOT_05_windowCountDockPolicy` |
| CASE-ROOT-06 | settings-S10 | A saved Settings change reaches the shell (default machine, refresh) | P1 | `CASE_ROOT_06_settingsReachShell` |
| CASE-ROOT-07 | settings-S16 | Pane shortcuts dispatch to the Settings page | P2 | `CASE_SET_16_rootDispatchesPaneShortcuts` |
| CASE-ROOT-08 | menubar-S19 | The live backend polls fast only while the main window is seen (shown, closed, hidden, in the Dock) | P1 | `CASE_ROOT_08_windowVisibilityDrivesLiveViewer` |
| CASE-ROOT-09 | containers-list-S23 | The Logs, Files and Stats menu items are on only while their tab shows (Containers 12) | P2 | `CASE_ROOT_09_containersTabItemsFollowTheTab` |
| CASE-ROOT-20 | m3-rev-4-01 | A fake or private run (DESK_NO_DEFAULT_COLIMA, COLIMA_HOME under /tmp/dk-, DESK_SETTINGS_SUITE) does not save window restoration to the account | P0 | `CASE_ROOT_20_privateRunsKeepWindowsOffTheAccount` |
| CASE-ROOT-32 | m5-leak | A private run clears every window's autosave name, so no `NSWindow Frame` key is saved (the status item's `NSStatusItem` key: CASE-ROOT-49) | P0 | `CASE_ROOT_32_privateRunDropsWindowAndStatusItemAutosave` |
| CASE-ROOT-33 | root | Started with no `--backend`, the release build (`cx.castle.colima-desk.app`) uses the live backend on the person's Colima; every other bundle id uses the fake world; `--backend` always wins | P0 | `LaunchDefaultBackendTests.CASE_ROOT_33_releaseBuildDefaultsToLiveEveryOtherBuildToFake` |
| CASE-ROOT-21 | menubar-S17 | A stop that fails keeps the question open with the sentence; Quit Anyway ends the app | P0 | `CASE_ROOT_21_quitStaysWhenAStopFails` |
| CASE-ROOT-10 | containers-list-S25 | Every keyed command has its key on its page (no two share a chord) | P1 | `CASE_ROOT_10_everyKeyedCommandHasItsKeyOnItsPage` |
| CASE-ROOT-11 | containers-list-S25 | The shell's chords are unique; Toggle Sidebar is Control-Command-S (M51) | P2 | `CASE_ROOT_11_shellChordsAreUnique` |
| CASE-ROOT-31 | root | Every menu item of Images, Volumes and Networks reaches its page; Volumes has Refresh (m3-rev-3-13, 09) | P1 | `RootFeatureTests.CASE_ROOT_31_everyResourceMenuItemDispatchesToItsPage` |
| CASE-ROOT-40 | root | A route's selection query is read and decoded (`new?name=<n>`) (machine-ux A0) | P2 | `RootFeatureTests.CASE_ROOT_40_routeQuery` |
| CASE-ROOT-41 | root | Containers `new` / `new?image=<ref>` opens New Container with the image (machine-ux A4) | P1 | `RootFeatureTests.CASE_ROOT_41_containersNewRoute` |
| CASE-ROOT-43 | root | Launch flags `--start-default on` or `off`, `--appearance`, `--window-size WxH`; without the start flag a person's run follows the setting, a fake or private run is off (machine-ux A2, M55) | P0 | `RootFeatureTests.CASE_ROOT_43_launchFlags` |
| CASE-ROOT-44 | shell-S42 | The root decides start on open once the settings are read: setting on by default, the flag wins, never while first run shows | P0 | `RootFeatureTests.CASE_ROOT_44_startOnOpenDecision` |
| CASE-ROOT-45 | shell-S48 | Open in New Window (parity C11): File > Open <Container/Image/Volume/Machine> in New Window ⌘I and the toolbar button open the selected item in its own window (detail only, its own store on the item's machine); off with nothing selected; ⌘W closes it | P1 | `RootFeatureTests.CASE_ROOT_45_openInNewWindow`, flow `open-in-new-window` |
| CASE-ROOT-46 | menubar-S23 | The status menu's Help submenu (parity B1) lists the Help menu's items and runs them like the Help menu | P2 | `RootFeatureTests.CASE_ROOT_46_statusMenuHelp` |
| CASE-ROOT-47 | about-S01 | The app menu's About Colima Desk opens the main window in front on the About page (D-041), not the standard panel; the sidebar row shows it in the main window | P1 | `RootFeatureTests.CASE_ROOT_47_aboutMenuOpensThePage`, flow `about-menu` |
| CASE-ROOT-48 | ps-prefs | Open in New Window's stores keep their small UI memory (Containers folds, the Logs tab's wrap and text size) in the app's settings store (`RootClients.appStorage`, a private run's own suite), never in the app's own domain (the test id's plist on three Macs) | P0 | `AppPrivateDefaultsTests.CASE_ROOT_48_itemWindowKeepsUIMemoryOffTheStandardDomain` |
| CASE-ROOT-49 | ps-prefs | A private run drops AppKit's writes to the app's own domain (`NSStatusItem VisibleCC …` when Settings turns the menu bar icon off, `NSWindow Frame …`); the item still hides and shows | P0 | `AppPrivateDefaultsTests.CASE_ROOT_49_privateRunKeepsAppKitStateOffTheStandardDomain` |
