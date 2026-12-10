# Spec: Connections page and Add connection sheet (CON-T1)

The Connections page lists the remote machines the app can manage: SSH hosts, TLS hosts and Kubernetes clusters (never the local Colima machines, which have the Machines page). The Add connection sheet puts a new one in. Both run on the fake world through the `Connections` client (`desk_model::clients::Connections`). Issues CON-001, CON-002, CON-003, CON-004, CON-009; S33 to S42 are the fleet actions and the watch on favourites (CON-007, CON-010). Ids `connections-S01` to `connections-S42`; test ids are `connections.<thing>`.

Words: a **connection** is a remote Docker host (over ssh or TLS) or a Kubernetes cluster that Colima Desk can show next to your local machines. Reachability reads "Reachable", "Connecting" or "Unreachable".

Platform: the page and the sheet are the same on macOS and Linux. Two scenarios differ in what they say and run: S21 (the terminal that accepts a host key) and S24 (the kubeconfig file chooser).

```gherkin
Feature: Connections page

  Scenario: connections-S01 The page shows that it is loading
    Given the connection list has been asked for and has not answered
    Then the page shows "Loading connections" and no row

  Scenario: connections-S02 Each row shows what is known of the connection
    Given the remote world
    When the page shows the list
    Then every SSH host, TLS host and Kubernetes cluster has a row
    And a row shows the name, a status dot and the word Reachable, Connecting or Unreachable
    And a reachable row shows its latency ("38 ms") and its engine version ("Docker 29.1.0") or Kubernetes version ("v1.31.4-eks-aeac579")
    And a Docker host shows "14 containers" and a cluster shows its pod count
    And a row says when it was last seen ("Last seen 3 h ago")
    And Colima machines are not rows

  Scenario: connections-S03 An unreachable row says why
    Given staging-2 does not answer
    Then its row reads Unreachable and a second line gives the cause in plain words ("Connection timed out after 10 s")
    And the detail adds what to do ("Check that the host is on and reachable, then press Test")

  Scenario: connections-S04 Rows are grouped by tag
    Given connections tagged prod, ci, staging and lab, and some with no tag
    Then the list has one section per tag, prod first, then the others by name, then "No tag"
    And a section title shows its tag and how many rows it has
    And a connection with several tags is listed under its first tag

  Scenario: connections-S05 The filter field narrows the list by text
    When the person types "stag" in the filter field
    Then only connections whose name, address or tag contains it stay, whatever the letter case
    And when nothing matches the list says "No connection matches" with a Clear Filter button

  Scenario: connections-S06 A tag chip narrows the list by tag
    When the person presses the chip "prod"
    Then only connections tagged prod stay and the chip is on
    When the person presses "All"
    Then every connection shows again

  Scenario: connections-S07 The star marks a favourite
    When the person presses the star of a connection
    Then it is stored as a favourite (the client's update) and the star is filled
    And a favourite shows first in its section

  Scenario: connections-S08 Selecting a connection shows its detail
    When the person selects a row (click, or the arrow keys then Return)
    Then the detail pane shows the name, the status, and a list of facts: Address, Kind, Engine or Kubernetes version, Latency, Containers or Pods, Last seen, Tags
    And the first row is selected when the page opens and a row exists

  Scenario: connections-S09 The detail of an unreachable connection says what to do
    Given the selected connection is unreachable
    Then the detail shows the error in a banner with its hint and a Test button
    When the person presses Test
    Then the connection is tried again and the row and detail show the new answer

  Scenario: connections-S10 Edit changes the name and tags
    When the person presses Edit on a stored connection
    Then a sheet "Edit connection" shows its Name and Tags (separated by commas)
    When the person changes them and presses Save
    Then the client's update stores them, the sheet closes and the list shows the change at once

  Scenario: connections-S11 Remove asks first and names the connection
    When the person presses Remove on prod-1
    Then an alert asks "Remove prod-1?" with the sentence "Colima Desk forgets this connection. The host and its containers are not touched." and the buttons Remove and Cancel
    And for a connection tagged prod the sentence adds "It is tagged prod."

  Scenario: connections-S12 Confirming Remove takes it out; Cancel does not
    When the person confirms
    Then the client's remove runs, the row goes and the selection moves to the next row
    When the person presses Cancel (or Esc)
    Then nothing changes

  Scenario: connections-S13 No connection yet
    Given the world has no stored connection
    Then the page says "No connections yet", explains "A connection is another machine Colima Desk can manage: a Docker host you reach over SSH or TLS, or a Kubernetes cluster from your kubeconfig." and offers Add Connection

  Scenario: connections-S14 The list cannot be read
    Given the client fails
    Then the page shows the problem in words with Try Again
    When the person presses Try Again
    Then the list is asked for again

  Scenario: connections-S15 Refresh reads the list again
    When the person presses Refresh
    Then the list is asked for again and the selection stays

Feature: Add connection sheet

  Scenario: connections-S16 Add opens the sheet with three tabs
    When the person presses Add Connection (the plus, or the button of the empty page)
    Then a sheet "Add connection" shows the tabs SSH, Kubernetes and Import, SSH first
    And Add is off until the tab has something to add, and Cancel (or Esc) closes the sheet

  Scenario: connections-S17 SSH offers the hosts of ~/.ssh/config
    Given ~/.ssh/config has prod-1, build-box, staging-2, ci-runner-1 and nas
    When the SSH tab shows
    Then each host is a row with its alias and user@address:port, and one already in the list says "Added" and cannot be picked
    When the person picks nas
    Then it is the selected host and Test and Add are on

  Scenario: connections-S18 SSH takes a typed address
    When the person types "deploy@203.0.113.7:2222" in "Or type user@host:port"
    Then the connection is that destination, named by its host, and a picked host is let go
    When the text is not an address (spaces, an empty user, a port that is not a number)
    Then the field says "Type an address like user@host or user@host:port" and Test and Add stay off

  Scenario: connections-S19 The Docker socket is optional
    When the person fills "Docker socket on the host" with /run/user/1000/docker.sock
    Then it is stored with the connection; left empty the host's default socket is used

  Scenario: connections-S20 Test shows the engine version
    When the person presses Test with nas picked
    Then the button shows a progress line while it runs
    And the result reads "Reachable · 25 ms · Docker 28.4.0 on Ubuntu 24.04.3 LTS"
    And changing the host, the typed address or the socket clears the result

  Scenario: connections-S21 Test failures say what to do
    When Test fails
    Then the result is a red line with the plain cause and what to do, for each of:
      | cause | words |
      | unknown host key | "The host key of nas is not known yet" · "Open a terminal and connect once to accept the key, then press Test" |
      | authentication failed | "nas refused the login for deploy" · "Check the user name and that your key is loaded (ssh-add), then press Test" |
      | no Docker | "Docker is not installed on nas, or its socket was not found" · "Install Docker there, or fill in the Docker socket, then press Test" |
      | timeout | "Connection timed out after 10 s" · "Check that the host is on and reachable, then press Test" |
    And for an unknown host key the line has a button "Open a terminal to accept the key"
    When the person presses it
    Then the demo does nothing harmful: it logs the command it would run ("ssh -o StrictHostKeyChecking=ask deploy@nas") and says so in the sheet
    Platform: on Linux the terminal is the desktop's default terminal emulator, on macOS Terminal.app; the demo opens none.

  Scenario: connections-S22 Add puts the connection in the page and the sidebar
    When the person presses Add with nas picked
    Then the sheet closes, the client's add stores it, the page shows nas in its section and selects it
    And the Connections group of the sidebar lists it at once (the shell reads the same client)
    And when the client refuses ("nas is already in the list") the sheet stays open and says why

Feature: Kubernetes tab

  Scenario: connections-S23 The Kubernetes tab reads a kubeconfig
    When the person opens the Kubernetes tab
    Then it shows the kubeconfig path (default ~/.kube/config) and one checkbox row per context: name, cluster, server, "current" on the current one
    And a context already in the list says "Added" and cannot be ticked
    And a file that cannot be read says so ("No kubeconfig at /tmp/x") with the path field left open

  Scenario: connections-S24 Another kubeconfig file can be chosen
    When the person types another path and presses Read (Choose File… opens the system file chooser in the real app; the demo reads the typed path)
    Then the contexts of that file replace the list and the ticks are cleared

  Scenario: connections-S25 Test lists the namespaces of the ticked contexts
    When the person ticks eks-staging and kind-dev and presses Test
    Then each ticked context shows its result: "Reachable · 84 ms · Kubernetes v1.31.4 · namespaces default, kube-system"
    And an expired token reads "The credentials for gke-prod have expired" · "Sign in again with your cloud's command, then press Test"

  Scenario: connections-S26 Add stores every ticked context
    When the person presses Add with two contexts ticked
    Then both appear on the page, each named by its context, tagged by nothing, and the sheet closes
    And Add is off while no context is ticked

Feature: Import tab

  Scenario: connections-S27 Import offers the Docker contexts that point at remote hosts
    Given docker contexts default (unix), ci-ssh (ssh://ci@ci-runner-1) and lab-tcp (tcp://10.0.5.20:2376)
    When the Import tab shows
    Then ci-ssh and lab-tcp are rows with their endpoint, ticked off, and default is not offered
    And with none to offer the tab says "No remote Docker contexts to import"

  Scenario: connections-S28 Importing turns the ticked contexts into connections
    When the person ticks ci-ssh and presses Import
    Then it is stored as a connection named ci-ssh with the ssh endpoint, and shows on the page
    And a tcp:// context is stored as a TLS-capable host with no certificates (the person adds them by Edit later)

Feature: Keyboard and states

  Scenario: connections-S29 Everything is reachable by keyboard
    Then Tab reaches the filter, the tag chips, the rows, the detail buttons and the sheet's controls in reading order
    And the arrow keys move the row selection, Return opens its detail, Esc closes a sheet or an alert, Return presses the default button of a sheet
    And ⌘N (Ctrl+N on Linux) opens Add connection

  Scenario: connections-S30 Every state can be drawn
    Then the page can be drawn loading, empty, failed, unreachable, filtered with no match, with the Add sheet on each tab, with a Test result of each kind, with the Edit sheet and with the Remove alert (`castle_render --state`)

  Scenario: connections-S31 A remote confirmation names the host
    Given a connection prod-1
    Then every question about acting on it names it: "Remove prod-1?"
    And the same words are used by the other pages for an action on a remote target (CON-009; "Remove 3 containers on prod-1?")

  Scenario: connections-S32 An action that fails says so
    Given Remove or Edit fails
    Then a banner at the top of the list gives the plain cause and how to go on, and the list is unchanged
```

Feature: Fleet actions (CON-007)

  Scenario: connections-S33 Several connections can be selected
    When the person presses Select in the toolbar, or Ctrl-clicks (⌘-clicks on the Mac) a row, or Shift-clicks a row
    Then a checkbox column shows at the left of the rows, only while selecting
    And Ctrl or the checkbox adds or takes out one row, Shift ticks every row between the last ticked one and this one, in the order of the list
    And a bar over the list says "3 selected" with Select All, Select None and Done, and the toolbar offers "Run on 3 connections"
    When the person presses Done
    Then the column and the ticks go, and a plain click selects one row again

  Scenario: connections-S34 Run on N connections asks what to run
    Given three connections are ticked
    When the person presses "Run on 3 connections"
    Then a sheet with that title offers: Prune images (with "Also remove images no container uses"), Pull an image (a field for the image name), Restart containers (by name, or by label, one field), Check connections
    And it offers how many run together (1 to 8, 3 at first)
    And Run is off while the choice is not complete (no image name, no container name or label)

  Scenario: connections-S35 Each target runs as its own operation, a few at a time
    When the person presses Run
    Then a progress sheet shows one row per connection: its name, then Waiting, a spinner with the last progress line, or its result ("Removed 4 images, freed 1.2 GB", "Pulled nginx:1.27", "Restarted 2 containers", "Reachable · 38 ms · Docker 28.4.0")
    And no more targets run together than the limit chosen
    And the line under the rows reads "2 of 4 finished" while it runs

  Scenario: connections-S36 A failure on one target does not stop the others, and the summary names it
    Given staging-2 does not answer
    When the run ends
    Then the other rows show their results, staging-2's row is red with its plain cause
    And the summary reads "3 done, 1 failed: staging-2: Connection timed out after 10 s"
    And with more than three failures it names three and says "and 2 more"

  Scenario: connections-S37 Cancel stops the run
    When the person presses Cancel (or Esc) while it runs
    Then what runs is stopped, what waits never starts, both rows read Cancelled, and the summary says "2 cancelled"
    And the button becomes Done; Esc presses Cancel

  Scenario: connections-S38 A prod-tagged target asks a second time
    Given one of the ticked connections is tagged prod
    When the person presses Run on an action that changes something
    Then an alert asks "Prune images on prod-1?" with "prod-1 is tagged prod. The action also runs on 2 other connections." and the buttons Run and Cancel
    And nothing runs until Run is pressed; Check connections changes nothing and does not ask

  Scenario: connections-S39 A cluster is skipped by actions that need Docker
    Given a Kubernetes cluster is ticked with Docker hosts
    When Prune images, Pull or Restart runs
    Then the cluster's row says "Skipped" with "A Kubernetes cluster has no Docker images or containers", and the summary counts "1 skipped"

Feature: Favourites that stop answering (CON-010)

  Scenario: connections-S40 A favourite that is unreachable for a minute is announced once
    Given prod-1 is a favourite and answers
    When it stops answering for a minute (the page asks for the list every 15 s)
    Then one desktop notification says "prod-1 is unreachable" with the cause, and a banner on the page says the same
    And a later list that still says it is unreachable sends no second notification
    And a favourite that is not a favourite, or that is back within the minute, sends none

  Scenario: connections-S41 The same favourite coming back is announced once
    Given the banner of prod-1 is showing
    When it answers again
    Then one notification and the banner say "prod-1 is back", and no more follow

  Scenario: connections-S42 Every fleet state can be drawn
    Then the page can be drawn selecting with some rows ticked, with the Run sheet on each action, with the prod question, with the progress sheet running, finished with a failure, finished well and cancelled, and with the banner of a favourite down and back (`castle_render --state`)
