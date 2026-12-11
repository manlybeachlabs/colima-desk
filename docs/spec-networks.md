# Spec: Networks page and resource empty states (RES-T1c)

The Networks page of the selected machine, plus the shared empty states of the Images, Volumes and Networks pages. Ids `networks-S01` to `networks-S20`. The page runs on the fake world through `NetworksClient`.

```gherkin
Feature: Networks list

  Scenario: networks-S01 The page lists the machine's networks
    Given the selected machine is running and has four networks
    When the person opens Networks
    Then the title says "Networks" with the subtitle "4 networks"
    And each row shows the name and one fact under it, the subnet (the driver for a network without one, as `host`); driver and containers are in the detail; the fact has its own id `networks-row-<name>-subtitle`
    And built-in networks carry a "Built-in" badge

  Scenario: networks-S02 The page shows that it is loading
    Given the list of networks has not arrived yet
    Then a loading line shows in place of the rows
    And Refresh loads the list again

  Scenario: networks-S03 No machine to show
    Given Colima has no machine, or the picked machine is stopped
    Then the page shows the engine-off state (networks-S24) with Create Default Machine or Start in place
    And "Machines…" opens the Machines page

  Scenario: networks-S04 A machine with no networks
    Given the machine answers with an empty list
    Then the page says "No networks" and offers "New Network"

  Scenario: networks-S05 A failed load says why and can be retried
    Given the engine is not reachable
    Then the page shows the problem in one sentence, with the recovery hint
    And "Try Again" loads the list again; coming back to the page keeps the problem on screen while it reads again

Feature: Inspect

  Scenario: networks-S06 Selecting a network shows its details
    Given the list is shown
    When the person selects "shop_default"
    Then a detail panel shows ID, driver, scope, subnet, gateway, internal, created and labels
    And selecting it again, or pressing Close, hides the panel

  Scenario: networks-S07 The detail lists the attached containers
    Given "shop_default" has containers attached
    Then the panel lists their names
    When the person presses a container name
    Then the Containers page opens with that container selected
    And a network with no containers says "No containers attached"

  Scenario: networks-S08 Built-in networks cannot be deleted
    Given "bridge" is selected
    Then Delete is dimmed and a line says built-in networks cannot be removed
    And no delete confirmation can be opened for it

Feature: Delete

  Scenario: networks-S09 Delete asks first, then removes the network
    Given "backup_net" is selected and has no containers
    When the person presses Delete and confirms
    Then the network leaves the list, the panel closes and a toast says "Deleted backup_net"

  Scenario: networks-S10 Cancel keeps the network
    Given the delete confirmation is open
    When the person presses Cancel or Escape
    Then nothing is removed

  Scenario: networks-S11 A network in use is not removed
    Given the network has containers attached
    When the person confirms the delete and the engine refuses
    Then the network stays and a notice gives the engine's sentence and what to do

  Scenario: networks-S22 A network with containers is blocked before anything is asked
    Given the network has containers attached
    When the person chooses Delete
    Then a dialog says "<name> is in use", names the containers and offers Show Container (the Containers page) and OK
    And the engine is not called; if a refusal still comes (a container joined meanwhile) the notice says "Network <name> is in use by <containers>"

  Scenario: networks-S23 The machine stops under the open page
    Given the page lists networks
    When the machine stops
    Then the page shows the no-machine state at once (it follows the machine's Docker events, as the Containers page does), and lists again when the machine runs

Feature: Create

  Scenario: networks-S12 The create sheet checks the name
    When the person presses "New Network" (or Command-N)
    Then a sheet asks for a name and a driver (bridge, macvlan, ipvlan)
    And "Create" is dimmed while the name is empty, has a character a network name cannot have, or is already taken
    And the problem shows in one sentence under the field

  Scenario: networks-S13 Creating runs in the list and selects the network (changed in round 2: background work)
    Given the name "backend" is free
    When the person presses Create
    Then the sheet closes at once and the list shows a row "backend" with "Creating…" (id `networks.job.<n>`)
    And when done the row says "Created backend" for a few seconds, the list reloads, "backend" is listed and, if nothing was selected, selected, and a toast says "Created backend"
    And the person can use the page, or any other page, while the row runs

  Scenario: networks-S14 A failed create shows in the list (changed in round 2)
    Given the engine refuses the new network
    Then the row says "Could not create backend" with the engine's sentence and offers Retry, Edit… and Dismiss
    And Edit… opens the sheet again with every field kept (name, driver, subnet, gateway, internal) and removes the row
    And checks the page can make by itself (empty or bad name, name taken, bad subnet) stay in the sheet and keep Create dimmed

Feature: Prune

  Scenario: networks-S15 Prune removes unused networks after a confirmation
    Given two networks have no containers and are not built-in
    When the person presses Prune and confirms
    Then those two leave the list and a toast says "Removed 2 networks"

  Scenario: networks-S16 Prune with nothing to remove
    Given every network is built-in or in use
    When the person presses Prune and confirms
    Then a toast says "No unused networks"

Feature: Small actions

  Scenario: networks-S17 Copy the network id
    Given a network is selected
    When the person presses Copy ID
    Then the id is on the pasteboard and the button says "Copied"

  Scenario: networks-S18 Filter the list
    Given the list has many networks
    When the person types part of a name in the filter
    Then only matching networks show, the subtitle counts them, and no match says "No networks match"

Feature: Resource empty states

  Scenario: networks-S19 Images, Volumes and Networks share one empty state
    Given the list of a resource page is empty
    Then the page shows an icon tile, one title, one sentence and one button in the same layout on all three pages (`EmptyListView`)
    And the ids are `<page>-empty` and `<page>-empty-primary`
    And the engine-off state says the same title and line on every page but the noun

  Scenario: networks-S20 Menu items and the Delete key act on the page
    When the person chooses New Network, Prune Unused Networks or Refresh Networks, or presses Command-Delete on a selected network
    Then the page opens the sheet, the prune dialog, reloads, or asks to delete (a built-in network is refused)
Feature: Engine off (T12, every Docker page)

  Scenario: networks-S24 The page shows the one engine-off state, never a flash
    Given the shell's engine state for the picked machine is not running
    Then the page shows the engine-off state centred under its title row, whatever the list did last (ids `networks-engine-off`, or `networks-engine-starting` while starting or creating)
    And a stopped machine says "default is stopped" · "Docker runs inside this machine. Start it to see your networks." with [Start default] and "Machines…" (and "work is running." [Show work] when another runs)
    And no machine says "No Colima machine yet" with [Create Default Machine] (the recommended machine, D-037) and "Customize…" (New Machine with the name default)
    And Colima not installed says so with `brew install colima` and [Check Again]; a failed start says "default didn't start" with Colima's message and [Try Again]
    And while starting or creating the same layout shows the step line ("Starting Docker… 0:12") and no buttons
    And before the shell's first machines read the page shows nothing (no Loading, no "No machine")
    And a machine known to be off is not asked for its networks

  Scenario: networks-S25 Quiet loads
    Then Loading ("Loading networks…") shows only for a load from nothing that takes longer than 300 ms
    And appearing again, Docker events, the engine coming back and a refresh of a shown list keep what is shown while they read again
    And Docker refusing (unreachable, machine not running) while the machine stops keeps what is shown: the engine-off state speaks once the shell sees the stop; only a refusal that lasts 10 s while the engine still reads as running is an error screen

  Scenario: networks-S27 The gap between Colima and Docker stays calm
    Given the person started the machine and Colima says running
    When Docker does not answer yet
    Then the page keeps "Starting Docker…" and asks again each second, never a blank or an error
    And after 60 s of refusals it says so in plain words

  Scenario: networks-S28 Sort menu
    Then the search row has a Sort menu: Name, Driver, Created; choosing the same field again turns the direction round

  Scenario: networks-S29 Unused networks folded at the end (owner's last notes, T2)
    Then Docker's own networks (bridge, host, none) and the networks with a container stay in the list, in the Sort menu's order
    And the networks with no container sit under "Unused" with their count at the end, folded at first; one press shows them, another folds
      them and closes a selected one's detail; the choice is kept in the app's settings suite; a search shows its matches inside the fold

```

## Accessibility ids

Page `page-networks`; `networks-list`, `networks-row-<name>`, `networks-filter`, `networks-new`, `networks-prune`, `networks-refresh`, `networks-error` (button `networks-error-action`), `networks-loading`, `networks-no-match`, `networks-notice-dismiss`, `networks-empty` and `networks-empty-primary`, `networks-row-<name>-subtitle`, `networks-engine-off` (`-title`, `-line`, `-start`, `-create`, `-customize`, `-machines`, `-show-other`, `-check`), `networks-engine-starting`, `networks-detail`, `networks-detail-close`, `networks-copy-id`, `networks-delete`, `networks-container-<name>`, `networks-notice`; `networks-blocked-dialog`; confirmations `networks-delete-confirm` and `networks-prune-confirm` (with `-confirm`, `-cancel`); sheet `networks-create`, `networks-create-name`, `networks-create-driver`, `networks-create-submit`, `networks-create-cancel`.

## Menu commands

File: New Network (Command-N), Prune Unused Networks (Shift-Command-K); View: Refresh Networks (Command-R). Command-Delete deletes the selected network (off while Search has the keyboard); Escape closes the panel.

## Rust app (v0.3): platform notes and added scenarios

The Rust page (`crates/desk_ui/src/networks`, state in `crates/desk_state/src/networks.rs`) follows the Swift page. Platform notes:

- The driver choice is the kit's segmented row (bridge, macvlan, ipvlan); the subnet sits under "Advanced options" and must be an IPv4 range like 172.30.30.0/24.
- Built-in networks (bridge, host, none) have no delete button and no row action; Copy ID is always there and writes the clipboard.
- Test ids are `networks-<thing>`.

```gherkin
  Scenario: networks-S30 New Network takes a name, driver and subnet (Rust)
    Given the New Network sheet is open
    Then Create is off until a name is typed; a bad subnet says "Use an IPv4 range like 172.30.30.0/24" and keeps Create off
    And creating closes the sheet, runs as a list row, then adds the network, selects it and shows "Created <name>"

  Scenario: networks-S31 Built-in networks cannot be deleted (Rust)
    Given bridge, host or none is selected
    Then the detail shows Copy ID only, and the row has no trash action
```
