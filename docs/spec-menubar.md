# Spec: menu bar launcher (MBR-T1)

A small menu in the menu bar that opens the app and shows what runs. A status icon with four states; the menu (T9, in this order): the header,
Open Colima Desk (⌘O), the Containers section (the running containers of the running machines), the Kubernetes line, the Machines section
(a submenu per machine), Help ▸, Check for Updates…, Settings… (⌘,), Quit Colima Desk (⌘Q). The Dock icon shows only while a window is open. Ids `menubar-S01`
to `S37`. Only Colima's own state shows: no other Docker app's name or context anywhere (T8).

```gherkin
Feature: The status icon

  Scenario: menubar-S01 The icon shows running when a machine runs
    Given a machine is running
    Then the menu bar icon is the brand kit's llama (a template image, 18 pt), whole, and VoiceOver reads "Colima running"

  Scenario: menubar-S02 The icon shows changing while a machine starts or stops
    Given a machine is starting or stopping
    Then the llama fades in step by step and VoiceOver reads "Colima changing state"

  Scenario: menubar-S03 The icon shows stopped when no machine runs
    Given every machine is stopped, or there are none
    Then the llama is faint and VoiceOver reads "Colima stopped"

  Scenario: menubar-S04 The icon shows an error when something went wrong
    Given a machine is in error, or the list of machines could not be read, or a start or stop failed
    Then the llama carries a badge and VoiceOver reads "Colima error"

Feature: Machines in the menu

  Scenario: menubar-S05 One submenu per machine with its state
    Given the machines "default" (running) and "work" (stopped)
    Then under a disabled "Machines" header the menu shows a submenu for each titled "default · Running", "work · Stopped"
    And a click on the title never starts or stops anything: the actions are inside the submenu (T9, coordinator review 2)

  Scenario: menubar-S06 A stopped machine offers Start
    Given a stopped machine
    When the person chooses Start in its submenu
    Then the title shows "Starting…" and then "Running"

  Scenario: menubar-S07 A running machine offers Stop
    Given a running machine with no running container
    When the person chooses Stop in its submenu
    Then the title shows "Stopping…" and then "Stopped"

  Scenario: menubar-S08 A machine that is busy cannot be started or stopped again
    Given a machine is starting
    Then its submenu has no Start, Stop or Restart item

  Scenario: menubar-S09 A failed start or stop says so
    Given Start fails
    Then the row shows the problem in one sentence, the machine keeps its state and the icon shows an error
    And pressing Start again tries again

  Scenario: menubar-S10 The menu loads the machines when it opens
    When the menu opens
    Then it shows "Looking for machines…" until the list arrives
    And every later open reads the list again while the rows (or the failure) already on show stay; Refresh shows the loading line
    And a start or stop anywhere in the app (the window, the picker) updates the rows and the icon without opening the menu

  Scenario: menubar-S11 No machines yet
    Given Colima has no machines
    Then the menu says "No machines yet" with "Create Default Machine…" (machine-ux M03)
    When the person chooses it
    Then the recommended default machine is created and activated for docker commands (D-037) and the main window opens on its progress

  Scenario: menubar-S12 Colima is not installed
    Given Colima is not installed
    Then the header says "Colima not installed" (never "Colima stopped", M40), the line says "Install it with Homebrew: brew install colima",
      Check Again reads again, and the icon is stopped

  Scenario: menubar-S13 The list could not be read
    Given reading the machines fails
    Then the menu shows the sentence and Try Again, and the icon shows an error

  Scenario: menubar-S14 Long names and many machines
    Given a machine with a very long name and more than eight machines
    Then names are shortened in the middle, the first eight rows show and "N more in Colima Desk…" opens the Machines page

Feature: Opening and leaving

  Scenario: menubar-S15 Open Colima Desk
    When the person chooses Open Colima Desk or presses ⌘O in the menu
    Then the app window opens and comes to the front

  Scenario: menubar-S16 Settings
    When the person chooses Settings… (⌘,)
    Then the app opens on the Settings page

  Scenario: menubar-S17 Quit asks once when machines run
    Given a machine is running
    When the person chooses Quit Colima Desk from this menu or from the app menu (⌘Q)
    Then the main window comes to the front and one question asks whether to stop the machines too, with a checkbox "Also stop the machines", Quit and Cancel
    And Quit with the box ticked stops the machines first, with it clear leaves them running, and Cancel closes the question and the app stays
    And the menu reads the machines again when Quit is chosen (a machine changed outside the app counts), and every 10 seconds while the app runs
    And the question also asks when a machine is starting or stopping ("work is still starting or stopping. Quitting now can leave it half done.")
    And while the machines stop the question stays open with "Stopping default…"; a stop that fails or takes longer than a minute shows its sentence with Quit Anyway and Cancel, and the app does not quit by itself

  Scenario: menubar-S36 Quit remembers the answer (owner, after 0.2.2)
    Given a machine is running and none is starting or stopping
    Then the quit question also has "Don't ask again" (off) under "Also stop the machines", with "You can change this in Settings > General."
      under it, as macOS's own "Do not show this message again"
    When the person ticks "Don't ask again" and presses Quit
    Then the answer is saved in Settings > General > "When quitting with machines running": "Stop the machines" when "Also stop the
      machines" was ticked, else "Keep them running"; Cancel saves nothing
    Given the saved choice is "Keep them running"
    When the person quits
    Then the app quits at once and the machines keep running
    Given the saved choice is "Stop the machines"
    When the person quits
    Then the main window comes to the front with the question in its stopping state ("Stopping default…") and the app quits once they stop;
      a stop that fails or takes longer than a minute shows its sentence with Quit Anyway and Cancel, as menubar-S17
    And while a machine is starting or stopping the question is asked whatever the choice (quitting could leave it half done)
    And "Ask every time" (the default) asks as menubar-S17

Feature: Saved connections in the menu (owner review R07-6)

  Scenario: menubar-S37 The menu lists the saved connections and opens them
    Given saved connections that are not Colima machines (remote Docker hosts, local engines, Kubernetes clusters)
    When the menu (the Mac's menu bar item, the Linux tray menu or its panel) opens
    Then after the Containers section a "Connections" section lists at most five of them, favourites first, then the one used last,
      then by name, each "prod-1 · Connected" (Checking…, Not answering, Sign in needed; the panel draws the state dot)
    And "Connection Manager…" ends the section, also when there is no saved connection, and opens the Connection Manager
    When the person chooses a connection
    Then its window opens, or comes forward when it is open; the Colima machines stay in the Machines section only

  Scenario: menubar-S18 Quit with nothing running does not ask
    Given no machine runs
    When the person chooses Quit
    Then the app quits at once

Feature: The Dock icon

  Scenario: menubar-S19 The Dock icon shows only while a window is open
    Given the app has no window open
    Then the app lives in the menu bar only
    When a window opens
    Then the Dock icon shows, and it goes away when the last window closes

Feature: Where docker commands go and a create (machine-ux A2)

  Scenario: menubar-S20 A create shows in the menu
    Given a machine is being created (from the window, the menu or cdesk)
    Then its row says "work · Creating… 1:12" (a row of its own while Colima does not list it yet) and the icon shows changing

  Scenario: menubar-S21 docker's machine and "Use for docker commands"
    Given docker commands go to default
    Then default's submenu title starts with `>_` (">_ default · Running") and its "Use for docker commands" is checked
    And choosing "Use for docker commands" in work's submenu has the app switch docker to work and keep it as the person's choice
      (the shell's switch, with its toast; the menu never writes where docker goes from its own reads, T7)
    And when the chosen machine is stopped its submenu says "default is stopped. docker commands wait for it." above Start (T7)
    And when docker commands go to another app no machine carries `>_` and no other app or context is listed (T8; there is no Context submenu)

  Scenario: menubar-S22 The header says what Colima is doing
    Then the menu starts with "default running · 3 containers" (one machine), "2 machines running · 14 containers", "No machine running",
      "default starting…", "No machines yet" or "Colima not installed"; the count comes once the containers are read

  Scenario: menubar-S23 Help submenu (parity B1, OrbStack's Help ▸)
    Then after Open Colima Desk a "Help" submenu (id `menubar-help`) lists the app's Help menu items (shell-S46), and each does what it does there
```

Feature: The running containers (T9)

  Scenario: menubar-S24 The Containers section lists what runs
    Given default runs shop (5 running), blog (3), metrics (3 running, 1 paused) and three lone containers (busy-20)
    Then under a disabled "Containers" header the menu shows one submenu per Compose project ("blog", "metrics", "shop", by name) holding
      its running containers, then one submenu per lone container ("cache", "dev-ubuntu", "docs")
    And stopped, paused and Kubernetes' own (k8s_*) containers are not listed

  Scenario: menubar-S25 Two machines run
    Given default and work run
    Then each machine's containers show under a disabled header with the machine's name; a machine with none says "No containers running"

  Scenario: menubar-S26 At most ten entries
    Given more than ten projects and lone containers run
    Then the first ten show and "N more in Colima Desk…" (N: the running containers not listed) opens the Containers page

  Scenario: menubar-S27 A container's submenu
    Then a container's submenu offers, like OrbStack's container menu but short: "Open in Browser" with one item per published TCP port
      ("localhost:8080"; none when no port), Logs, Terminal, Restart, Stop
    And Logs and Terminal open the window on that container's tab of that machine
    And Restart and Stop act at once with no question (one container, like OrbStack); the list is read again after

  Scenario: menubar-S28 A project's submenu
    Then a project's submenu lists its running containers (each its own submenu), then Restart All and Stop All

  Scenario: menubar-S29 Nothing running
    Given no container runs, or no machine runs
    Then the section says "No containers running" (disabled); a stopped machine's containers are never listed

  Scenario: menubar-S30 The menu reads when it opens and never waits
    When the menu opens
    Then it reads the containers of every running machine, each on its own
    And while a read runs the last known list stays with "Updating…" under the header; a slow or failed engine never blocks the menu
      (a failed read says "Couldn't read the containers of default." and keeps the last list)

  Scenario: menubar-S31 The Kubernetes line
    Given Kubernetes is on for default and 6 pods run
    Then after the containers "Kubernetes: 6 pods running" opens the Pods page of default (with two such machines: "Kubernetes on work: …")

  Scenario: menubar-S32 A machine's submenu
    Then it offers Start or Stop, Restart (running), Use for docker commands (running, Colima machines only), Open in Colima Desk
    And Open in Colima Desk shows the Machines page with the machine selected

  Scenario: menubar-S33 Stop on a machine with running containers asks
    Given default has 12 running containers
    When the person chooses Stop in default's submenu
    Then the main window comes forward with "Stop default?" "Its 12 running containers stop too, and docker commands that use it stop
      working until you start it again." with Cancel and Stop (the words of Monitor's question); Cancel keeps it running
    (Why a question here and none for one container: a machine's stop ends all its containers and docker commands at once.)

  Scenario: menubar-S34 Check for Updates…
    Then "Check for Updates…" sits above Settings… and asks the updater (Sparkle's own window answers; a copy that cannot update says so)
    And in the Rust app the Software Update window opens and answers (updates-S20, S22); the panel keeps no line of its own under the row

  Scenario: menubar-S38 Update Ready (Rust app)
    Given an update is downloaded and ready to install
    Then the menu bar menu and its panel start with "Update Ready: Install and Relaunch…" and a separator, and pressing it opens the
      Software Update window at "Ready to Install" (updates-S22); with no update ready the row is not there

Ids: `menubar-header`, `menubar-open`, `menubar-check-updates`, `menubar-containers-header`, `menubar-containers-updating`, `menubar-containers-empty`,
`menubar-containers-machine-<machine>`, `menubar-project-<machine>-<project>`, `menubar-container-<machine>-<name>` (the drawn menu adds
`-port-<port>`, `-logs`, `-terminal`, `-restart`, `-stop`; a project `-restart-all`, `-stop-all`), `menubar-containers-more`,
`menubar-kubernetes-<machine>`, `menubar-machines-header`, `menubar-machine-<machine>` (the drawn menu adds `-start`, `-stop`, `-restart`,
`-docker`, `-open`), `menubar-stop-question`, `menubar-quit-question` (its boxes `-checkbox` and `-remember`). Older ids: `menubar-creating`, `menubar-create-default`, `menubar-docker-<machine>` (the drawn menu's `>_`).
