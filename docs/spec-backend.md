# Spec: the backend (BKD-T1)

The in-process backend behind every live client and `cdesk`: a state store per machine, a poller and the Docker event intake that
keep it fresh, an operation queue with progress and cancel, one error model, and the live clients over the adapter ports.
Ids `backend-S01` to `S19`. Test cases: [test-cases-backend.md](test-cases-backend.md).

```gherkin
Feature: State store per machine

  Scenario: backend-S01 A refresh lists every machine
    Given Colima has the machines "default" (running) and "work" (stopped)
    When the backend refreshes
    Then the store holds both machines with their status, in Colima's order

  Scenario: backend-S02 A running machine's store holds its Docker objects
    Given "default" runs with Docker
    When the backend refreshes "default"
    Then the store of "default" holds its containers, images, volumes and networks
    And the time of the refresh

  Scenario: backend-S03 A stopped machine's store is empty and says why
    Given "work" is stopped
    When the backend refreshes "work"
    Then the store of "work" has no containers and its problem reads "Machine work is not running"

  Scenario: backend-S04 A machine with Kubernetes on also holds its pods
    Given "default" runs with Kubernetes on
    When the backend refreshes "default"
    Then the store of "default" holds its pods of every namespace

Feature: Poller and Docker events

  Scenario: backend-S05 While a window is open the poller asks Colima every few seconds
    Given a window is open
    Then the backend lists the machines again every few seconds (3 by default)

  Scenario: backend-S06 With no window open the poller slows down
    Given every window is closed
    Then the backend lists the machines again only every 30 seconds

  Scenario: backend-S07 While an operation runs the poller asks every second
    Given a machine is starting
    Then the backend lists the machines every second until the start ends

  Scenario: backend-S08 A burst of Docker events refreshes the containers once
    Given "default" runs and the backend follows its Docker events
    When ten containers stop within a fraction of a second
    Then the store of "default" refreshes its containers once, shortly after the burst

  Scenario: backend-S09 A broken event stream does not stop the backend
    Given the Docker event stream of "default" ends with an error
    Then the backend keeps polling and follows the events again on a later poll

Feature: Operation queue

  Scenario: backend-S10 Starting a machine shows its progress and ends running
    Given "work" is stopped
    When the person starts "work"
    Then an operation "start work" shows Colima's progress lines as they come
    And it ends succeeded and the store shows "work" running

  Scenario: backend-S11 One operation at a time per machine
    Given "work" is starting
    When the person also asks to delete "work"
    Then the delete waits queued and runs only after the start has ended

  Scenario: backend-S12 Operations on different machines run side by side
    Given "default" is stopping
    When the person starts "work"
    Then the start runs at once without waiting for the stop

  Scenario: backend-S13 Cancelling a queued operation means it never runs
    Given a delete of "work" waits behind a start
    When the person cancels the delete
    Then it ends cancelled and Colima is never asked to delete

  Scenario: backend-S14 Cancelling a running operation stops it
    Given "work" is starting
    When the person cancels the start
    Then the operation ends cancelled and the caller hears "Cancelled"

  Scenario: backend-S15 A failed operation keeps the error and its hint
    Given Colima fails to start "work" with "disk is full"
    When the person starts "work"
    Then the operation ends failed with the message "disk is full"
    And the caller gets the same error

  Scenario: backend-S16 Pulling an image streams its progress into the operation
    Given "default" runs
    When the person pulls "nginx:latest"
    Then the pull's status lines go to the operation "pull nginx:latest" and to the caller
    And the operation ends succeeded and the images of "default" refresh

Feature: One error model

  Scenario: backend-S17 Common problems read in plain words with a hint
    When the person asks for a machine that does not exist
    Then the error reads "No machine named ghost" with "Choose another machine or create one"
    When the person lists the containers of a stopped machine
    Then the error reads "Machine work is not running" with "Start the machine first"
    When Colima is not installed
    Then every machine call fails with "Colima is not installed" and the Homebrew command

  Scenario: backend-S18 Any failure of an adapter comes out as a DeskError
    Given an adapter fails with an error of its own
    Then the client throws a DeskError, and a cancellation reads "Cancelled"

Feature: Live clients over the ports

  Scenario: backend-S19 Every live client answers through the backend's ports
    Given the backend runs on the Colima, Docker, kubectl and host ports
    Then machines, containers, exec, stats, files, images, volumes, networks, Kubernetes, contexts, settings, system and operations
    all answer from those ports, each Docker call on the machine's own socket

  Scenario: backend-S20 A test that answers is the target's reachability at once
    Given a saved target the poller saw unreachable (a cluster whose sign-in expired), waiting out its back-off
    When a test of that connection answers (the Test button, or the test after Sign in)
    Then the connection list says it is reachable at once, the back-off ends and its lists are read now
    And a test that says the host does not answer makes it unreachable the same way; testing an unsaved connection changes nothing

  Scenario: backend-S21 A machine's state is Colima's answer (R07-4)
    Given a Colima machine the poller last saw stopped (or running), then started (or stopped) outside the window
    When the live connection list is read
    Then the machine reads as `colima list` says now, the same state Overview and Machines show; the poller only adds its counts
```
