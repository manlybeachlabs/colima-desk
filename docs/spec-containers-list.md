# Spec: containers list and Info tab (CTR-T1)

The Containers page of the selected machine: a list grouped by Compose project with loose containers below, search, a running/all filter, row and group actions, a right-click menu, keyboard use, and a detail column with the tab bar (Info, Stats, Logs, Terminal, Files) and the Info tab. Ids `containers-list-S01` to `S19`; the test cases are in `docs/test-cases-containers-list.md`.

Accessibility ids: page root `page-containers`; controls `containers-<control>` (see the table at the end).

```gherkin
Feature: Containers list

  Scenario: containers-list-S01 The page loads the containers of the selected machine
    Given the selected machine "default" is running with 20 containers
    When the person opens the Containers page
    Then a loading line shows until the list arrives
    And the title row reads "Containers" with the subtitle "14 running"

  Scenario: containers-list-S02 Containers are grouped by Compose project, loose ones below
    Given containers of the projects "blog", "metrics" and "shop" and 6 without a project
    Then each project shows as a group row with the project icon, its name and "N of M running"
    And the group's containers show under it, and the 6 loose containers show below every group

  Scenario: containers-list-S03 A group folds and unfolds
    Given the group "shop" is open
    When the person presses the group's arrow
    Then the group's containers are hidden and the arrow points right
    And pressing it again shows them

  Scenario: containers-list-S04 Each row shows the container
    Then a row shows an image icon, the container name, the image and tag, and a state dot (green running, grey stopped, orange paused or unhealthy)
    And a long name is cut at the end and never pushes the actions out

  Scenario: containers-list-S05 Search narrows the list by name, image or project
    When the person types "nginx" in the search field
    Then only containers whose name, image or project contain "nginx" show, inside their groups
    And when nothing matches, a line says no container matches

  Scenario: containers-list-S06 The filter shows running containers or all
    Given the filter is "All"
    When the person picks "Running" in the filter menu
    Then stopped, created and exited containers are hidden and groups with none running are hidden

  Scenario: containers-list-S07 Selecting a row shows its detail
    When the person presses the row "shop-web-1"
    Then the row is selected and the detail column shows the tab bar with Info chosen and the container's details

  Scenario: containers-list-S08 Up and down arrows move the selection
    Given "shop-web-1" is selected
    When the person presses the down arrow
    Then the next visible row is selected, and the up arrow goes back; it stops at the first and last row

  Scenario: containers-list-S09 Stop and start a container from its row
    Given "shop-web-1" is running
    When the person presses its Stop button (shown on hover and on the selected row)
    Then the row shows it is busy, then shows it stopped, and the subtitle counts one fewer running
    And Start on a stopped row starts it again

  Scenario: containers-list-S10 Open the published port
    Given "shop-web-1" publishes port 8080
    When the person presses its link button or "Open Port" in the right-click menu
    Then http://localhost:8080 opens in the browser
    And a container without a published port has no link button and the menu item is dimmed

  Scenario: containers-list-S11 Delete a container after a confirm
    When the person presses Delete on a row, the menu item, or Command-Delete on the selected row
    Then a confirm asks "Delete shop-web-1?" with a red Delete button
    And Delete removes it (a running one is removed with force) and the selection moves to the next row
    And Cancel keeps it

  Scenario: containers-list-S12 The right-click menu
    When the person right-clicks a row
    Then the menu offers Start, Stop, Restart, Open Port, Copy ID and Delete
    And Start is dimmed on a running container and Stop on a stopped one
    And Copy ID puts the full id on the pasteboard and a toast says "Copied"

  Scenario: containers-list-S13 Start, stop or delete a whole group
    When the person uses the group row's Start, Stop or Delete (hover, or right-click)
    Then the action runs on every container of the group; Delete asks first, naming the group and its count

  Scenario: containers-list-S14 Command-F puts the cursor in the search field
    When the person presses Command-F
    Then the search field takes the focus

  Scenario: containers-list-S15 Empty, stopped machine and error states
    Given a machine with no containers
    Then the page says "No containers" with a sentence on how to run one
    Given the machine is stopped or no machine is selected
    Then the page says so instead of a list
    Given loading fails
    Then an error screen shows the message with Try Again, which loads again

  Scenario: containers-list-S16 A failing action keeps the row and says why
    When stopping a container fails
    Then the row is no longer busy and a toast shows the error message

Feature: Detail column and Info tab

  Scenario: containers-list-S17 The tab bar switches the detail tabs
    Given a container is selected
    Then the tab bar shows Info, Stats, Logs, Terminal and Files with Info chosen
    When the person picks another tab, that tab's view shows; a group shows Info only

  Scenario: containers-list-S18 The Info tab of a container
    Given "shop-db-1" is selected
    Then Info shows image, status, health, restarts, created, ports, mounts, networks, labels and command
    And each value that can be copied has a copy button

  Scenario: containers-list-S19 The Info tab of a group
    Given the group "shop" is selected
    Then Info shows its members with state dots and the Compose working folder
    And "Show in Finder" opens that folder, and pressing a member selects it
```

## Accessibility ids

| Control | Id |
|---|---|
| Page root | `page-containers` |
| Search field | `containers-search` |
| Filter menu | `containers-filter` |
| Refresh | `containers-refresh` |
| Group row / its fold arrow | `containers-group-<project>` / `containers-group-<project>-toggle` |
| Group start, stop, delete | `containers-group-<project>-start`, `-stop`, `-delete` |
| Container row | `containers-row-<name>` |
| Row link, start, stop, delete | `containers-row-<name>-open`, `-start`, `-stop`, `-delete` |
| Delete confirm | `containers-delete-confirm` (buttons `-confirm`, `-cancel`) |
| Tab bar / a tab | `containers-tabs` / `containers-tab-<info,stats,logs,terminal,files>` |
| Info values | `containers-info-<field>`, copy buttons `containers-info-<field>-copy` |
| Show in Finder | `containers-info-show-in-finder` |
| Group member | `containers-info-member-<name>` |
| Empty, error, no machine | `containers-empty`, `containers-error`, `containers-no-machine` |
