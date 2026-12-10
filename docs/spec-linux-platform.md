# Spec: Colima Desk on Linux (LNX)

What only Linux needs. Ids `linux-S01`… . This file has one part per job; this part is **the tray icon, the launcher panel and working without a tray**
(LNX-001, LNX-002, job v03-p1-tray: `linux-S01` to `linux-S18`). Autostart, notifications, links, secrets and the Docker group page add their own
ids after S18 in their own parts. The behaviour and the words come from the Swift menu bar ([spec-menubar.md](spec-menubar.md), `Sources/FeatureMenuBar`);
this part says what changes on Linux. Standards: freedesktop StatusNotifierItem (SNI) and its DBusMenu, over the session bus, with `ksni` on `zbus`
(pure Rust, Unlicense; no C library, no GPL).

```gherkin
Feature: The tray icon (a StatusNotifierItem)

  Scenario: linux-S01 The app puts one icon in the tray
    Given a desktop with a StatusNotifierWatcher and a host (KDE, Cinnamon, XFCE, GNOME with the AppIndicator extension)
    When the app starts
    Then one item with the id "colima-desk" and the title "Colima Desk" is registered on the session bus, once

  Scenario: linux-S02 The icon shows what Colima is doing (menubar-S01 to S04)
    Then the icon is whole while a machine runs, faint while every machine is stopped, half-faint while one starts or stops,
      and carries a badge dot when something went wrong
    And the tooltip reads "Colima running", "Colima stopped", "Colima changing state" or "Colima error"

  Scenario: linux-S03 Light and dark icons
    Given the desktop's panel is dark (colour scheme "prefer dark")
    Then the glyph is drawn light, and on a light panel dark; the icon is sent as pixmaps in 22, 32 and 48 pixels (ARGB), so no icon theme is needed
    And when the scheme changes the icon follows without a restart

  Scenario: linux-S04 Click opens the panel, middle click opens the window
    When the person clicks the icon (Activate, with the pointer's position)
    Then the launcher panel opens (linux-S07), and a second click closes it
    When the person middle-clicks (SecondaryActivate)
    Then the app window opens and comes to the front

  Scenario: linux-S05 The tray menu has the same actions (right click)
    Then the menu (DBusMenu) lists, in this order: the header (disabled), "Open Colima Desk", a "Machines" header with one submenu per machine
      ("default · Running") holding Start or Stop, "Settings…", "Quit Colima Desk"
    And choosing an item sends the same event as the panel's button with that meaning
    And a machine that is starting or stopping has no Start or Stop item (menubar-S08)

Feature: The launcher panel

  Scenario: linux-S06 What the panel shows
    Then from the top: the header ("default running · 3 containers", "2 machines running · 14 containers", "No machine running", "default starting…",
      "No machines yet", "Colima not installed"), "Open Colima Desk", a Machines section with one row per machine (name, state, Start or Stop),
      "Settings…" and "Quit Colima Desk"
    And while the list loads it says "Looking for machines…"; when reading fails it says the sentence with "Try Again" (menubar-S10, S12, S13)
    And more than eight machines show the first eight and "N more in Colima Desk…" (menubar-S14), long names are shortened in the middle

  Scenario: linux-S07 Where the panel opens
    Given the person clicked the icon at the point (x, y)
    Then the panel is a small borderless window, 320 points wide, with its edge next to the pointer and kept inside the screen
    And when no position is known (opened by keyboard, or a desktop that sends 0, 0) it opens at the top right of the screen, 8 points from the edges
    And on Wayland, where a window cannot choose its place, the compositor places it and nothing breaks

  Scenario: linux-S08 The panel closes when it loses focus
    When the person clicks elsewhere, switches window or presses Escape
    Then the panel closes, and nothing it showed is lost (the next open reads the machines again)
    And choosing an action closes it

  Scenario: linux-S09 Start and Stop in a row (menubar-S05 to S09)
    Given the machine "work" is stopped
    When the person presses Start
    Then the row says "Starting…" with no button, then "Running"; a failure shows its sentence in the row and the machine keeps its state

  Scenario: linux-S10 Stop on a machine with running containers asks (menubar-S33)
    Given default has 12 running containers
    When the person presses Stop on its row
    Then the main window opens with "Stop default?" and nothing stops until the person agrees; with no running container Stop acts at once

  Scenario: linux-S11 Open, Settings and Quit are events for the app
    When the person chooses "Open Colima Desk", "Settings…" or "Quit Colima Desk"
    Then the app gets one event (OpenWindow, OpenSettings, Quit), and the window opens on the page or the quit question of Settings
      (Quit with machines running asks as menubar-S17, S36)

Feature: Working without a tray

  Scenario: linux-S12 No tray is found
    Given GNOME without the AppIndicator extension, or no StatusNotifierWatcher, or a watcher with no host
    When the app starts
    Then it does not wait for a tray: the app lives in the dock or the launcher as any window does, and no error shows

  Scenario: linux-S13 Closing the window without a tray never hides the app
    Given there is no tray
    When the person closes the last window
    Then the app asks once or quits as Settings > General > "When quitting with machines running" says (menubar-S17, S36) and never keeps running unseen
    Given there is a tray
    Then closing the window leaves the app in the tray

  Scenario: linux-S14 Settings says so once
    Given there is no tray
    Then Settings > General shows one notice: "No system tray found. Colima Desk stays in your dock or launcher, and closing the window quits it.
      On GNOME, the AppIndicator extension adds a tray." with Dismiss
    And after Dismiss it never shows again (the choice is saved), and with a tray it never shows

  Scenario: linux-S15 A tray that appears later is used
    Given the app started with no tray and the person turns the AppIndicator extension on
    Then the app registers its icon, the notice goes away and closing the window leaves the app in the tray

  Scenario: linux-S16 A tray that goes away is noticed
    Given a tray was in use and the watcher leaves the bus
    Then the app treats it as no tray (linux-S12 to S14), and registers the icon again when the watcher returns

Feature: Safe tests and rules

  Scenario: linux-S17 Tests never touch the person's session
    Then every test of the tray runs against a private bus (`dbus-run-session`), a temporary XDG_CONFIG_HOME and XDG_DATA_HOME, and a private
      StatusNotifierWatcher written for the test; a test that finds the real session bus refuses to run

  Scenario: linux-S18 No sudo, no Docker, no real machine
    Then the tray and the panel only read and change what the app's clients give them (the fake world in the demo); they never run sudo and never write
      outside the app's own folders
```

Ids (test ids of the panel): `menubar.panel`, `menubar.header`, `menubar.open`, `menubar.machines`, `menubar.machine.<name>`,
`menubar.machine.<name>.start`, `menubar.machine.<name>.stop`, `menubar.more`, `menubar.loading`, `menubar.error`, `menubar.retry`,
`menubar.settings`, `menubar.quit`. Tray menu ids (DBusMenu labels' ids, the same as the events): `menubar-open`, `menubar-machine-<name>-start`,
`menubar-machine-<name>-stop`, `menubar-settings`, `menubar-quit`.
