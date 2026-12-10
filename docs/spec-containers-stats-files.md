# Spec: container Stats and Files tabs (CTR-T3)

The Stats and Files tabs of the container detail page. Ids `containers-stats-files-S40` to `S59`. Accessibility ids are `containers-stats-<control>` and `containers-files-<control>`.

```gherkin
Feature: Container stats

  Scenario: containers-stats-files-S40 Stats shows a loading state until the first sample arrives
    Given a running container "web" on the selected machine
    When the person opens the Stats tab
    Then the tab says "Waiting for the first reading" and shows no figures
    And the next reading replaces it with the charts

  Scenario: containers-stats-files-S41 Stats shows the current value above each chart
    Given the Stats tab of "web" has a reading
    Then four cards show CPU in percent, Memory as "used of limit", Network as receive and send speeds, and Disk I/O as read and write speeds
    And every card has a chart of the last two minutes

  Scenario: containers-stats-files-S42 The charts keep the last two minutes
    Given readings keep arriving for more than two minutes
    Then readings older than two minutes are dropped
    And the charts never hold more than two minutes of time

  Scenario: containers-stats-files-S43 Network and disk speeds come from the growing totals
    Given the engine reports totals of bytes received, sent, read and written
    Then the tab shows the bytes per second between two readings
    And a total that goes down (the container restarted) shows 0, never a negative speed

  Scenario: containers-stats-files-S44 A group sums its members
    Given a compose project "shop" with running members
    When the person opens the Stats tab of the group
    Then CPU, memory, memory limit, network and disk speeds are the sum of the running members
    And the title says how many containers are summed

  Scenario: containers-stats-files-S45 A container that is not running has nothing to chart
    Given a stopped container
    When the person opens the Stats tab
    Then it says the container is not running and no readings are asked for

  Scenario: containers-stats-files-S46 A failed reading shows the problem and Try Again
    Given the engine cannot be read
    Then the tab shows the problem in plain words with a Try Again button
    And Try Again starts the readings again and clears the old charts

  Scenario: containers-stats-files-S47 Pause freezes the charts and Resume goes on
    Given live charts
    When the person presses Pause
    Then no new readings are taken and the charts stay as they are
    And Resume starts the readings again

  Scenario: containers-stats-files-S48 Leaving the tab stops the readings
    Given live charts
    When the person leaves the tab or the container
    Then the readings stop

  Scenario: containers-stats-files-S49 Long names and big groups stay readable
    Given a container with a very long name, or a group of 20 members
    Then the title is cut in the middle (a group's; a container's name is in the pane's header above the tab bar and the tab does not say it again), the figures are not cut, and every chart has a spoken label with its current value

Feature: Container files

  Scenario: containers-stats-files-S50 Files opens at the top folder with folders first
    Given a running container
    When the person opens the Files tab
    Then the table shows directly under the toolbar row (OrbStack's: no action bar, no path bar at the top), folders first, then files,
      each in name order
    And the columns are Name · Date Modified · Size · Kind; a folder has a disclosure triangle and no size

  Scenario: containers-stats-files-S51 A folder opens in place
    Given the table of "/"
    When the person presses the triangle of "etc" (or double-clicks it)
    Then what is inside shows under it, one level in, read from the container the first time it opens ("Reading…" meanwhile)
    And pressing the triangle again closes it (a selection inside it goes); a link to a folder takes the table into that folder and a slim
      path line with Up leads back

  Scenario: containers-stats-files-S52 The list sorts by name, size or modified
    Given a list of files
    When the person presses the Size header
    Then files sort by size, biggest last first press, and pressing again reverses
    And folders stay first

  Scenario: containers-stats-files-S53 An empty folder says so
    Given a folder with nothing in it
    Then the list says "This folder is empty"

  Scenario: containers-stats-files-S54 A small text file shows a preview
    Given a text file under 256 KB
    When the person selects it
    Then its text shows beside the list, with the path and size above it

  Scenario: containers-stats-files-S55 A binary or big file has no preview but can be downloaded
    Given a file that is not text, or bigger than 256 KB
    When the person selects it
    Then the preview says why there is none and Download stays available

  Scenario: containers-stats-files-S56 Download puts the file in Downloads
    Given a selected file
    When the person presses Download
    Then the file is saved in the Downloads folder, a name that is taken gets a number
    And a line says "Saved name to Downloads"; a failure says what went wrong

  Scenario: containers-stats-files-S57 Copy path copies the full path
    Given a selected file or folder, or none
    When the person presses Copy Path
    Then the full path of the selection (the open folder when none) is on the clipboard and a line says "Copied"

  Scenario: containers-stats-files-S58 A folder that cannot be read shows the problem
    Given a folder that cannot be listed
    Then the problem shows in plain words with Try Again and the path bar still works

  Scenario: containers-stats-files-S59 Long names, many rows, links and keys
    Given a folder with 500 rows, very long names and a link
    Then the list scrolls, long names are cut in the middle, a link shows its target
    And Up, Copy Path and Download have keyboard shortcuts in the menus

  Scenario: containers-stats-files-S60 The sample Disk I/O series is plausible
    Given the invented Stats readings of the snapshot surfaces
    Then the read and write speeds move smoothly from second to second and never drop to zero in a plateau

  Scenario: containers-stats-files-S62 Dates are absolute
    Given files modified in the past, now, or with a clock ahead of the Mac
    Then Date Modified reads like "Nov 16, 2026 at 12:22 AM", never "in 0 sec." or any "in …"

  Scenario: containers-stats-files-S63 Copy Path, Download and Open in Terminal are in the menus
    Given the Files tab
    Then a row's right-click menu offers Copy Path, Download (a file) and Open in Terminal; the toolbar's ⋯ menu offers the same for the
      selection, and Refresh
    And Open in Terminal shows the page's Terminal tab (a volume has none: the item is not offered)

  Scenario: containers-stats-files-S64 An image's and a volume's Files on the in-memory world
    Given the in-memory fake backend
    Then an image's temporary container and a volume's helper list their trees as over the fake Docker daemon (/etc for an image, README.txt
      and data under /volume for a volume)

  Scenario: containers-stats-files-S61 The browser's root
    Given a Files browser with a root ("/" for a container or an image, "/volume" for a volume's helper)
    Then Up is off at the root, the path bar starts at the root, and a path above it opens the root
```

## Platform notes (the Rust app, Linux first)

- Platform note (S41): memory shows in MB below 1 GB ("48 MB of 8 GB") and in GB above, on every platform.
- Platform note (S56): Download opens the system's file chooser, which starts in the person's Downloads folder; a taken name gets a number ("app (2).json"). On Linux the chooser is the desktop portal dialog.
- Platform note (S57, S63): Copy Path writes to the system clipboard (on Linux the clipboard and the primary selection are separate; only the clipboard is written). "Open in Terminal" switches to the Terminal tab of the same container, started in the folder; it does not open a terminal program of the computer.
- Platform note (S62): dates read "Nov 16, 2026 at 12:22 AM" in the person's time zone and the 12-hour form of the Swift page; the machine's locale does not change the order.
