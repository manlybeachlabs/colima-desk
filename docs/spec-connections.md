# Spec: Connections page and Add connection sheet (CON-T1)

The Connections page lists the remote machines the app can manage: SSH hosts, TLS hosts and Kubernetes clusters (never the local Colima machines, which have the Machines page). The Add connection sheet puts a new one in. Both run on the fake world through the `Connections` client (`desk_model::clients::Connections`). Issues CON-001, CON-002, CON-003, CON-004, CON-009; S33 to S42 are the fleet actions and the watch on favourites (CON-007, CON-010); S43 to S56 are the management of many hosts (design O3 of `ux1-design`, owner round 1); S57 to S59 are work that takes time (owner round 2: it runs on the page, not in the sheet). Ids `connections-S01` to `connections-S59`; test ids are `connections.<thing>`.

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
    Then every SSH host, TLS host and Kubernetes cluster has a row, one line high: star, Name, Address, Status, Engine, Tags, Used
    And Status reads "● Reachable · 38 ms", "● Unreachable" (orange) or "Connecting…", and the dot has the same tone
    And Engine reads "Docker 29.1", "Kubernetes v1.31" or, for a host where Colima was found missing, "Docker 28.4 · no Colima"
    And a prod tag is a badge in the Tags cell, and Used reads "now", "2 min", "3 h" or a date
    And the detail (not the row) gives the containers or pods and the last time the connection answered
    And Colima machines are not rows

  Scenario: connections-S03 An unreachable row says why
    Given staging-2 does not answer
    Then its row reads "● Unreachable" in orange (one line, S02) and its detail gives the cause in plain words ("Connection timed out after 10 s")
    And the detail adds what to do ("Check that the host is on and reachable, then press Test")

  Scenario: connections-S04 Rows are grouped by tag
    Given connections tagged prod, ci, staging and lab, and some with no tag
    Then the list has one section per tag, prod first, then the others by name, then "No tag"
    And a section title shows its tag and how many rows it has, and a section folds
    And a connection with several tags is listed under its first tag
    And favourites are not in their tag's section: they have their own section on top (S46)

  Scenario: connections-S05 The search field narrows the list by text
    When the person types "stag" in "Search name, address or tag", which sits at the left of the list's header (Ctrl+F, ⌘F put the keyboard in it; Escape clears it)
    Then only connections whose name, address or tag contains it stay, whatever the letter case, and the subtitle reads "3 of 54 connections"
    And when nothing matches the list says "No connection matches" with a Clear Filter button

  Scenario: connections-S06 A tag chip narrows the list by tag
    When the person presses the chip "prod"
    Then only connections tagged prod stay and the chip is on
    When the person presses "All"
    Then every connection shows again

  Scenario: connections-S07 The star marks a favourite
    When the person presses the star of a connection
    Then it is stored as a favourite (the client's update) and the star is filled
    And it moves into the Favourites section on top of the list (S46)

  Scenario: connections-S08 Selecting a connection shows its detail
    When the person selects a row (click, or the arrow keys then Return)
    Then the detail pane shows the name, the status, and a list of facts: Address, Kind, Engine or Kubernetes version, Latency, Containers or Pods, Last seen, Tags
    And the first row is selected when the page opens and a row exists

  Scenario: connections-S09 The detail of an unreachable connection says what to do
    Given the selected connection is unreachable
    Then the detail shows the error in a banner with its hint and a Test button
    When the person presses Test
    Then the connection is tried again and the row and detail show the new answer

  Scenario: connections-S10 Edit changes every field (see S49)
    When the person presses Edit… on a stored connection
    Then a sheet "Edit connection" shows its Name, Address, Identity file, Docker socket and Tags (separated by commas)
    When the person changes them and presses Save
    Then the client stores them, the sheet closes and the list shows the change at once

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

  Scenario: connections-S17 SSH offers the hosts of ~/.ssh/config, to tick (see S53)
    Given ~/.ssh/config has prod-1, build-box, staging-2, ci-runner-1 and nas
    When the SSH tab shows
    Then each host is a row with a checkbox, its alias and user@address:port, and one already in the list says "Added" and cannot be ticked
    When the person ticks nas
    Then the sheet offers "Test 1" and "Add 1 Host"

  Scenario: connections-S18 SSH takes a typed address
    When the person types "deploy@203.0.113.7:2222" in "Or type user@host:port"
    Then the connection is that destination, named by its host, and it counts as one more host beside the ticked ones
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

  Scenario: connections-S22 Add puts the connection in the page and the switcher
    When the person presses Add with nas ticked
    Then the sheet closes, the client's add stores it, the page shows nas in its section and selects it
    And the connection switcher lists it at once (the shell reads the same client); the sidebar has no row for it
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
    And a bar over the list says "3 selected" with Select All, Select None, Remove… (S52) and Done, and the toolbar offers "Run on 3 connections"
    When the person presses Done
    Then the column and the ticks go, and a plain click selects one row again

  Scenario: connections-S34 Run on N connections asks what to run
    Given three connections are ticked
    When the person presses "Run on 3 connections"
    Then a sheet with that title offers: Prune images (with "Also remove images no container uses"), Pull an image (a field for the image name), Restart containers (by name, or by label, one field), Check connections
    And it offers how many run together (1 to 8, 3 at first)
    And Run is off while the choice is not complete (no image name, no container name or label)

  Scenario: connections-S35 Each target runs as its own operation, a few at a time
    When the person presses Run (after the prod question of S38, when there is one)
    Then the sheet closes at once and the run is a row above the table (S57), not a sheet in the way: a spinner, "Prune images on 3 connections", "2 of 3 done", a thin bar and Cancel
    And each target runs as its own operation, and no more run together than the limit chosen
    And at the end the row says the result line of S36 and has Details; Details opens the progress sheet: one row per connection, its name, then Waiting, a spinner with the last progress line, or its result ("Removed 4 images, freed 1.2 GB", "Pulled nginx:1.27", "Restarted 2 containers", "Reachable · 38 ms · Docker 28.4.0"), the result line under the rows and Done

  Scenario: connections-S36 A failure on one target does not stop the others, and the summary names it
    Given staging-2 does not answer
    When the run ends
    Then the row turns into a failed row with the summary "2 done, 1 failed: staging-2: Connection timed out after 10 s" and the buttons Retry, Details and Dismiss
    And Details shows the other rows with their results and staging-2's row red with its plain cause
    And with more than three failures the summary names three and says "and 2 more"
    And Retry runs again only the targets that failed (the row reads "Prune images on staging-2"); the ones that were done are not touched

  Scenario: connections-S37 Cancel stops the run
    When the person presses Cancel on the row while it runs
    Then what runs is stopped, what waits never starts, both read Cancelled, and the row says "2 cancelled" (with what finished before: "1 done, 2 cancelled") and keeps its Details and Dismiss; Retry is for a run that failed

  Scenario: connections-S38 A prod-tagged target asks a second time
    Given one of the ticked connections is tagged prod
    When the person presses Run on an action that changes something
    Then an alert asks "Prune images on prod-1?" with "prod-1 is tagged prod. The action also runs on 2 other connections." and the buttons Run and Cancel
    And nothing runs until Run is pressed; Check connections changes nothing and does not ask
    And Run on the alert starts the run as a row (S35); Cancel starts nothing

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
    Then the page can be drawn selecting with some rows ticked, with the Run sheet on each action, with the prod question, with the run as a row running, failed, done and cancelled, with Details of a failed run (the progress sheet), and with the banner of a favourite down and back (`castle_render --state`)

Feature: Work that takes time (owner round 2)

  Scenario: connections-S57 A run does not block the page and does not stop when the page is left
    Given Run was pressed on three connections
    Then the Run sheet is gone and the page can be used: other connections can be selected, other sheets opened
    And the run is a job of the window's store (`desk_state::jobs`, `JobKind::Fleet`), not of the page: when the person opens another page and comes back, the row is there with where the run stands, and a run that ended meanwhile says its summary
    And the row stays until Dismiss (it carries Details); when a run ends the list of connections is read again (versions, counts)
    And the page has no sidebar item, so there is no running count in the sidebar for it

  Scenario: connections-S58 The row of a run, in each state
    Then a running row has the spinner, the title "<action> on <N> connections" (the connection's name when it is one), "<n> of <N> done", a thin bar and Cancel
    And a row that ended well has the check, the summary words ("3 done"), Details and Dismiss
    And a row that failed has the red triangle, the summary words, Retry, Details and Dismiss
    And ids are `connections.jobs`, `connections.job.<n>` (its text is "title — words") and `.cancel`, `.retry`, `.details`, `.dismiss` after it

  Scenario: connections-S59 Test and Add stay in their sheets
    Given the rule of `docs/rust-page-contract.md` ("Work that takes time"): a sheet's main button closes it and the work shows on the list
    Then Test (on the Add and Edit sheets) only reads: it asks one host for its engine version, takes a few seconds, writes nothing, and its answer is the thing the person is waiting for under the field, so it stays in the sheet
    And Add connection and Edit connection make one small local write (the connections file): it is done at once, a refusal ("A connection with this name already exists") is shown under the field where it can be fixed, and the sheet closes when it is done, so there is nothing to wait for on the list
    And only the "Run on N connections" run, which changes many hosts, takes minutes and can fail on some of them, is moved to the page

Feature: Many connections (design O3)

  Scenario: connections-S43 The list is a table with its search on top
    Given the world busy-54-linux
    Then the list header has "Search name, address or tag" (Ctrl+F, ⌘F), the chips "All 54", one per tag with its count and "● Unreachable 3", then the Group and Sort menus
    And each connection is one row, 34 high: star, Name, Address, Status, Engine, Tags, Used; the window shows about 14 rows at 800 high
    And only the rows on screen are drawn

  Scenario: connections-S44 Chips filter by tag and by status
    When the person presses the chip "ci 12"
    Then only connections tagged ci stay and the subtitle reads "12 of 54"
    When the person presses "● Unreachable 3"
    Then only the unreachable connections stay; pressing it again, or "All 54", shows every connection again
    And the status chip is not there while every connection answers

  Scenario: connections-S45 Sort
    When the person presses the header of Name, Address, Status, Engine or Used, or chooses Sort: Name, Status or Last Used
    Then the rows are in that order inside each section; a second press of the same header reverses it
    And Status puts unreachable connections first, then connecting, then reachable by latency; Last Used puts the most recent first

  Scenario: connections-S46 Group and favourites
    When the person chooses Group: Tag, Kind or None
    Then the sections are by first tag (prod first, "No tag" last), by kind (Hosts, Clusters) or there is one list
    And Favourites are always the section on top, whatever the group, and a favourite is not repeated in its own section
    And a section folds and opens

  Scenario: connections-S47 The detail has the actions and the facts
    When the person selects nas
    Then the detail has the kind tile, the name with the status ("Reachable · 25 ms"), and Use (default), Test, Edit… and a ⋯ button
    And the facts are Address, From ("~/.ssh/config (Host nas)" or "Added by hand"), Key, Docker socket ("default" when none), Engine and OS ("Docker 28.4 on Fedora 41"), Colima ("Not installed · Install…" or "0.10.3"), Containers or Pods, Tags and Last used
    And Install… opens the Machines page of that host, which shows the install plan

  Scenario: connections-S48 Use switches the connection and keeps the page
    When the person presses Use on prod-1
    Then the connection switcher shows prod-1 and every page is built again on it
    And the page does not jump (S70 of the shell no longer opens Containers or Pods): the Connections page stays, the toast says "Showing prod-1", and the person goes on to any page, all of which show prod-1
    And the connection's "last used" time is stored

  Scenario: connections-S49 Edit changes every field
    When the person presses Edit… on a host added by hand
    Then Name, Address (user@host:port), Identity file, Docker socket and Tags can be changed
    And Save is off while the name is empty or the address is not an address ("Type an address like user@host or user@host:port")
    When the address or the socket changes the connection has a new identity: it is stored as a new entry with the same favourite mark and the old one is removed, and the selection follows it
    And for a host added from ~/.ssh/config the address and the identity file are shown read-only from the config with "Edit in ~/.ssh/config…" (it opens the file), and only Name, Docker socket and Tags are editable

  Scenario: connections-S50 Duplicate
    When the person chooses Duplicate in the detail's ⋯ menu
    Then Edit opens on "nas copy" with the same fields, and Save adds it as a second connection (another user or port on the same host)
    And Save stays off while the copy has the same address as the original: a connection is known by its address (`docker/ssh://deploy@nas:2222`), so the same destination is the same connection, whatever its socket
    And for a host from ~/.ssh/config the address cannot change, so its copy can be saved only after the person changes the host in ~/.ssh/config (a known limit; a second socket on one destination is not a separate connection)

  Scenario: connections-S51 Copy SSH Command and Open in Terminal
    When the person chooses Copy SSH Command for deploy@nas:2222 with the identity file ~/.ssh/id_ed25519
    Then "ssh -i ~/.ssh/id_ed25519 -p 2222 deploy@nas" is on the clipboard and a toast says "Copied"
    When the person chooses Open in Terminal
    Then a terminal opens on that command (the demo opens none: it says what it would run, as S21 does)
    And both are only offered for an SSH host

  Scenario: connections-S52 Remove several
    Given the person is in Select mode with prod-1, prod-2, nas and ci-runner-3 ticked
    When the person presses Remove… in the selection bar
    Then an alert asks "Remove 4 connections?" with "prod-1, prod-2, nas and ci-runner-3 are forgotten. The hosts and their containers are not touched." and Remove and Cancel
    And with a prod-tagged connection among them a second alert asks "Really remove prod-1 and prod-2?" ("prod-1 is tagged prod." for one) before anything is removed
    And Remove 4 removes each one, tells how many went ("Removed 4 connections") and ends Select mode; a failure on one is named in a banner and the others still go

  Scenario: connections-S53 Add many from ~/.ssh/config
    Given ~/.ssh/config has 28 hosts and 3 patterns
    When the SSH tab of Add connection shows
    Then the title "Hosts in ~/.ssh/config · 28 hosts" (the entries that are not patterns), a filter field "Filter ~/.ssh/config" and Select All (Select None while some are ticked) stand over the list; every Host has a checkbox, a host already in the list says "Added", a pattern ("*.internal") is grey, says "pattern — not a host" and cannot be ticked
    And a field "Tag the 4 new hosts:" and the buttons "Test 4" and "Add 4 Hosts" (the default) follow the number ticked; the typed user@host:port stays below the list and counts as one
    And Select All ticks every host that is not added yet and matches the filter; Add stores each with the tag typed and with the alias it came from
    And the third tab is named "Docker contexts" (it imports those)

  Scenario: connections-S54 The empty page offers the config
    Given the world has no stored connection and ~/.ssh/config has hosts
    Then the empty page has a second button "Add from ~/.ssh/config" that opens the Add sheet on the SSH tab

  Scenario: connections-S55 Many connections stay fast
    Given the world busy-54-linux
    Then the table draws only the rows on screen, tests run only for rows on screen and favourites, a few at a time, and typing a name's first letters on the table selects the first connection that starts with them

  Scenario: connections-S56 Every state of the page can be drawn
    Then `castle_render --state` draws the page with 54 connections, sorted by status, grouped by kind, with the unreachable chip on, searching, with a host from ~/.ssh/config selected, with the ⋯ menu open, with the Edit sheet of a hand-added host and of a config host, with Duplicate, with several ticked and the Remove question, with the prod second question, and the Add sheet on the SSH tab with hosts ticked
