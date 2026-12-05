# Spec: Networks page and resource empty states (RES-T1c)

The Networks page of the selected machine, plus the shared empty states of the Images, Volumes and Networks pages. Ids `networks-S01` to `networks-S20`. The page runs on the fake world through `NetworksClient`.

```gherkin
Feature: Networks list

  Scenario: networks-S01 The page lists the machine's networks
    Given the selected machine is running and has four networks
    When the person opens Networks
    Then the title says "Networks" with the subtitle "4 networks"
    And each row shows the name, the driver, the subnet and how many containers are attached
    And built-in networks carry a "Built-in" badge

  Scenario: networks-S02 The page shows that it is loading
    Given the list of networks has not arrived yet
    Then a loading line shows in place of the rows
    And Refresh loads the list again

  Scenario: networks-S03 No machine to show
    Given no machine is selected, or the selected machine is stopped
    Then the page says "No machine running" and offers "Open Machines"
    And pressing it opens the Machines page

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

  Scenario: networks-S13 Creating a network adds it and selects it
    Given the name "backend" is free
    When the person presses Create
    Then the sheet closes, "backend" is in the list and selected, and a toast says "Created backend"

  Scenario: networks-S14 A failed create stays in the sheet
    Given the engine refuses the new network
    Then the sheet stays open with the engine's sentence under the form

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
    Given the list of a resource page is empty, or no machine is running
    Then the page shows one title, one sentence and one button in the same layout on all three pages
    And the ids are `<page>-empty` and `<page>-empty-action`
    And no machine selected, or a machine that is not running, shows the same state with "Open Machines" on all three pages (never an error screen)

  Scenario: networks-S20 Menu items and the Delete key act on the page
    When the person chooses New Network, Prune Unused Networks or Refresh Networks, or presses Command-Delete on a selected network
    Then the page opens the sheet, the prune dialog, reloads, or asks to delete (a built-in network is refused)
```

## Accessibility ids

Page `page-networks`; `networks-list`, `networks-row-<name>`, `networks-filter`, `networks-new`, `networks-prune`, `networks-refresh`, `networks-error` (button `networks-error-action`), `networks-loading`, `networks-no-match`, `networks-notice-dismiss`, `networks-empty` and `networks-empty-action`, `networks-detail`, `networks-detail-close`, `networks-copy-id`, `networks-delete`, `networks-container-<name>`, `networks-notice`; `networks-blocked-dialog`; confirmations `networks-delete-confirm` and `networks-prune-confirm` (with `-confirm`, `-cancel`); sheet `networks-create`, `networks-create-name`, `networks-create-driver`, `networks-create-submit`, `networks-create-cancel`.

## Menu commands

File: New Network (Command-N), Prune Unused Networks (Shift-Command-K); View: Refresh Networks (Command-R). Command-Delete deletes the selected network (off while Search has the keyboard); Escape closes the panel.
