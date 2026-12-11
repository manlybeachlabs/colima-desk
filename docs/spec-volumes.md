# Spec: Volumes page (RES-003)

The Volumes page lists the Docker volumes of the selected machine: name, driver, size and the containers that use each one. The person creates a volume, deletes one that nobody uses, removes every unused volume at once and copies a volume's mountpoint. Ids `volumes-S01` to `S19`. Controls carry the accessibility id `volumes-<control>`; the page root is `page-volumes`.

```gherkin
Feature: Volumes list

  Scenario: volumes-S01 The page shows a loading state, then the volumes of the selected machine
    Given the machine "default" is running and has 6 volumes
    When the person opens Volumes
    Then the page says it is loading
    And then it lists the 6 volumes with the subtitle "6 volumes · 1.96 GB" style count and total size

  Scenario: volumes-S02 Each row shows name, driver, size and who uses it
    Given the list is shown
    Then every row shows the volume name, the driver, the size and "In use by shop-db-1" or "Not in use"
    And rows are sorted by name
    And a volume with an unknown size shows a dash
    And a long name is cut in the middle and the full name is the help text

  Scenario: volumes-S03 Search narrows the list by name
    Given the list is shown
    When the person types "shop" in the search field
    Then only the volumes whose name contains "shop" stay
    And when nothing matches the page says "No volume matches" with the typed text and a Clear button

  Scenario: volumes-S04 A machine with no volumes shows an empty page
    Given the machine has no volumes
    When the person opens Volumes
    Then the page says "No volumes yet" with one sentence and a "Create Volume" button

  Scenario: volumes-S05 A failed load shows an error screen with Try Again
    Given the volumes cannot be read
    When the person opens Volumes
    Then the page shows the error in one sentence with Try Again and Details
    And Try Again reads the volumes again and shows the list when it works

Feature: Looking at one volume

  Scenario: volumes-S06 Selecting a row shows its details
    Given the list is shown
    When the person selects "shop_db-data"
    Then a detail panel shows name, driver, mountpoint, size, created date, labels and the containers that use it

  Scenario: volumes-S07 Closing the detail panel clears the selection
    Given "shop_db-data" is selected
    When the person presses Close on the panel
    Then no row is selected and the panel is gone

Feature: Creating a volume

  Scenario: volumes-S08 New Volume opens a sheet
    Given the list is shown
    When the person presses New Volume or Command-N (the same key as New on Images and Networks)
    Then a sheet "New Volume" opens with an empty Name field
    And Create is dimmed until the name is allowed

  Scenario: volumes-S09 The name is checked while typing
    Given the New Volume sheet is open
    When the name is a single character, starts with a dash, has a space, or is already used
    Then a one-sentence problem shows under the field in plain words and Create stays dimmed
    And a name of letters, digits, dot, dash or underscore (two characters or more) shows no problem

  Scenario: volumes-S10 Creating runs in the list and selects the volume (changed in round 2: background work)
    Given the sheet holds the allowed name "cache-data"
    When the person presses Create
    Then the sheet closes at once and the list shows a row "cache-data" with "Creating…" (id `volumes.job.<n>`)
    And when the work is done the row says "Created cache-data" for a few seconds, the list reloads, "cache-data" is in the list and, if nothing was selected, selected, and a toast says "Created cache-data"
    And the person can use the page, or any other page, while the row runs; the row is still there when they come back

  Scenario: volumes-S11 A failed create shows in the list, not in a sheet (changed in round 2)
    Given the sheet held an allowed name and the engine refuses
    When the person pressed Create
    Then the row says "Could not create cache-data" with the engine's reason, and offers Retry, Edit… and Dismiss
    And Retry runs the same work again; Edit… opens the New Volume sheet again with the name kept and removes the row; Dismiss removes the row
    And only checks the page can make on its own (an empty or bad name, a name already used) stay in the sheet, under the field, with Create dimmed

Feature: Deleting volumes

  Scenario: volumes-S12 Deleting an unused volume asks first, then removes it
    Given "scratch" is not in use
    When the person presses Delete on its row or panel
    Then a dialog asks "Delete scratch?" and says the data is lost
    And pressing Delete removes it from the list, closes the dialog, clears the selection and shows a toast

  Scenario: volumes-S13 Cancelling the dialog keeps the volume
    Given the delete dialog for "scratch" is open
    When the person presses Cancel or Escape
    Then the dialog closes and "scratch" is still listed

  Scenario: volumes-S14 A volume in use cannot be deleted
    Given "shop_db-data" is used by "shop-db-1"
    When the person presses Delete on it
    Then a dialog says the volume is in use by shop-db-1 and that the container must be removed first
    And it offers Show Container and OK, and nothing is removed

Feature: Removing unused volumes

  Scenario: volumes-S15 Prune removes unused volumes and says how much space it freed
    Given 1 volume is not in use and takes 4 MB
    When the person presses Remove Unused
    Then a dialog says "Remove 1 unused volume?" with the space it frees
    And on confirm the unused volumes are gone and a toast says "Removed 1 volume · freed 4 MB"

  Scenario: volumes-S16 With nothing to remove, Remove Unused is dimmed
    Given every volume is in use
    Then Remove Unused is dimmed and its help text says no volume is unused

Feature: Copy and jump

  Scenario: volumes-S17 Copy Mountpoint copies the path
    Given "shop_db-data" is selected
    When the person presses Copy next to the mountpoint
    Then the button says "Copied" and a toast says "Mountpoint copied"

  Scenario: volumes-S18 Show Container opens the Containers page on that container
    Given "shop_db-data" is selected and used by "shop-db-1"
    When the person presses "shop-db-1" in the panel
    Then the Containers page opens with that container selected

Feature: Machines

  Scenario: volumes-S22 The machine stops under the open page
    Given the page lists volumes
    When the machine stops
    Then the list stays while Docker refuses, and the engine-off state shows as soon as the shell sees the stop (never "Cannot reach Docker" in between); the list comes back quietly when the machine runs

  Scenario: volumes-S23 Refresh
    When the person presses the Refresh button or chooses View > Refresh Volumes (Command-R)
    Then the page reads the volumes again

  Scenario: volumes-S19 Choosing another machine reloads the list
    Given the page shows the volumes of "default"
    When the selected machine becomes "work"
    Then the page reads the volumes of "work", drops the selection and shows them

Feature: Engine off (T12, every Docker page)

  Scenario: volumes-S24 The page shows the one engine-off state, never a flash
    Given the shell's engine state for the picked machine is not running
    Then the page shows the engine-off state centred under its title row, whatever the list did last (ids `volumes-engine-off`, or `volumes-engine-starting` while starting or creating)
    And a stopped machine says "default is stopped" · "Docker runs inside this machine. Start it to see your volumes." with [Start default] and "Machines…" (and "work is running." [Show work] when another runs)
    And no machine says "No Colima machine yet" with [Create Default Machine] (the recommended machine, D-037) and "Customize…" (New Machine with the name default)
    And Colima not installed says so with `brew install colima` and [Check Again]; a failed start says "default didn't start" with Colima's message and [Try Again]
    And while starting or creating the same layout shows the step line ("Starting Docker… 0:12") and no buttons
    And before the shell's first machines read the page shows nothing (no Loading, no "No machine")
    And a machine known to be off is not asked for its volumes

  Scenario: volumes-S25 Quiet loads
    Then Loading ("Loading volumes…") shows only for a load from nothing that takes longer than 300 ms
    And appearing again, Docker events, the engine coming back and a refresh of a shown list keep what is shown while they read again
    And Docker refusing (unreachable, machine not running) while the machine stops keeps what is shown: the engine-off state speaks once the shell sees the stop; only a refusal that lasts 10 s while the engine still reads as running is an error screen

Feature: New Volume like OrbStack

  Scenario: volumes-S26 The New Volume sheet explains itself
    When the person opens New Volume
    Then the sheet is 470 wide with the title "New Volume" and the line "A volume keeps container data inside the machine default, apart from any container, so it survives when the container is deleted."
    And the name sits in a card with its label at the left (placeholder "my-data"); an empty name is allowed (Docker picks one)
    And each row says one fact under the name, the size; driver and users are in the detail
    And deleting says "Its data is deleted. This can't be undone."

  Scenario: volumes-S27 Import from File…
    When the person chooses Import from File… on the New Volume sheet and picks a .tar
    Then the sheet closes at once and the list shows a row "Importing x.tar… A of B" with Cancel
    And when it is done the volume is listed (selected if nothing was) with the toast "Imported x.tar into name"

  Scenario: volumes-S28 A bad archive shows in the list (changed in round 2)
    When the archive is not a tar
    Then the row says "Could not import x.tar" with the reason in plain words, and offers Retry, Edit… and Dismiss; no volume is left behind
    And Cancel on a running import stops it and removes the row without a failure

  Scenario: volumes-S29 Volume detail tabs
    Given a volume is selected
    Then the detail has Info and Files tabs; Files browses /volume through a helper container that is never started
    And the helper is removed when the tab, the row, the machine or the page changes

  Scenario: volumes-S30 Sort menu
    Then the search row has a Sort menu: Name, Size, Created; choosing the same field again turns the direction round

  Scenario: volumes-S31 The gap between Colima and Docker stays calm
    Given the person started the machine and Colima says running
    When Docker does not answer yet
    Then the page keeps "Starting Docker…" and asks again each second, never a blank or an error

  Scenario: volumes-S32 Unused volumes folded at the end (owner's last notes, T2)
    Then the volumes a container uses come first under "In Use"; the unused ones sit under "Unused" with their count at the end, folded at
      first (the disclosure arrow, as a Containers project row's); one press shows them, another folds them and closes a selected one's detail
    And the choice is kept in the app's settings suite and read again when the page shows (a relaunch too)
    And a search shows its matches inside the fold (it opens while the search has words); with no volume in use the page says
      "No volume is in use." above the header

```

## Rust app (v0.3): platform notes and added scenarios

The Rust page (`crates/desk_ui/src/volumes`, state in `crates/desk_state/src/volumes.rs`) follows the Swift page. Platform notes:

- **Import takes a path** in the New Volume sheet (no portable file picker): "Import from .tar…" asks for the archive path.
- **No export.** The volumes client has no export call, so the page has none; the Swift page has none either.
- **Copy Mountpoint writes the clipboard** and shows the toast "Mountpoint copied".
- Test ids are `volumes-<thing>`.

```gherkin
  Scenario: volumes-S33 Import from a path in the New Volume sheet (Rust)
    Given the New Volume sheet is open with a valid name
    When "Import from .tar…" is pressed and a path is given
    Then the sheet closes and the volume is created from the archive as a list row "Importing x.tar… A of B", and the toast says "Imported x.tar into <name>"
    And a path that is not a .tar ends the row with "Docker could not unpack this file: unexpected EOF. Choose a .tar archive." and Retry, Edit… and Dismiss
    And the dependency-date stamp on an imported volume is gone: the list is reloaded from the engine (volumes-S93 dropped)

  Scenario: volumes-S34 No export (Rust)
    Then the page offers no export; the client has no call for it

  Scenario: volumes-S35 A host where no volume is in use still lists its volumes (E4)
    Given every volume is unused
    Then the "Unused" fold is open at first, so the page is never a lone header, and pressing its header neither folds it nor closes a selected volume's detail
```
