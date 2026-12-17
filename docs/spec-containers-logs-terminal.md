# Spec: container Logs and Terminal tabs (CTR-T2)

The Logs tab and the Terminal tab of a container's detail page. Both work on the machine in `SelectedMachine` and one container. Ids `containers-logs-terminal-S20` to `S40`; control ids `logs-<control>` and `terminal-<control>`.

```gherkin
Feature: Logs tab

  Scenario: containers-logs-terminal-S20 Opening Logs shows the last lines and follows
    Given the container "shop-web-1" is running
    When the person opens the Logs tab
    Then the last 500 lines show, oldest first, and the view sits on the newest line
    And the Follow switch is on

  Scenario: containers-logs-terminal-S20a The four switches of the Logs bar are icons that say their state
    Then Follow (`logs-follow`, an arrow to the bottom), Timestamps (`logs-time`, a clock), Colours (`logs-colours`, a paintbrush) and
      Wrap (`logs-wrap`, wrapped lines) are icon buttons, filled in the accent colour when on and plain when off
    And resting on one shows its tooltip with the state ("Follow new lines: on", "Timestamps: off", "Colours: off", "Wrap long lines: on"),
      and its accessible label says the same (design-forms-S21); the same holds for the pods' Logs bar

  Scenario: containers-logs-terminal-S21 New lines arrive while following
    Given the Logs tab is following
    When the container writes a new line
    Then the line appears at the foot and the view stays on it

  Scenario: containers-logs-terminal-S22 Turning Follow off freezes the view
    Given the Logs tab is following
    When the person turns Follow off (the arrow-to-bottom switch), or scrolls up by hand
    Then Follow turns off and the view stays where it is
    And a note says how many new lines came in ("12 new lines")
    When the person turns Follow on
    Then the note goes away and the view jumps to the newest line

  Scenario: containers-logs-terminal-S23 Search highlights every match
    Given the log has 12 lines with "slow query"
    When the person types "slow query" in the search field
    Then every match is highlighted and the field says "1 of 12"

  Scenario: containers-logs-terminal-S24 Next and previous move between matches
    Given a search with several matches
    When the person presses Next (or Return, or Command-G)
    Then the next match is marked and scrolled into view; after the last one it goes back to the first
    When the person presses Previous (Shift-Command-G)
    Then it goes to the match before, and before the first it goes to the last

  Scenario: containers-logs-terminal-S25 A search with no match says so
    When the person searches for text no line has
    Then the field says "No matches" and Next and Previous are dimmed

  Scenario: containers-logs-terminal-S26 Timestamps can be hidden
    Given lines show their time
    When the person turns Timestamps off
    Then the lines show only their text, and copy and save leave the time out as well

  Scenario: containers-logs-terminal-S27 Lines from stderr are red
    Given a line was written to stderr
    Then it shows in the red of the design, and a copy of it starts with "[stderr]"

  Scenario: containers-logs-terminal-S28 Colour codes are removed or shown
    Given a line holds colour codes (for example a green "OK")
    When Colours is off, the line shows "OK" in the normal colour with no codes
    When Colours is on, "OK" shows green
    And copy and save never contain colour codes

  Scenario: containers-logs-terminal-S29 Copy the selection
    Given the person selected three lines
    When the person presses Copy (Command-C)
    Then the three lines are on the pasteboard and the button says "Copied"
    And with nothing selected, Copy takes every line in view

  Scenario: containers-logs-terminal-S30 Save the log to a file
    When the person presses Save and chooses a place
    Then a text file with every line in view is written there, named after the container
    And a toast says "Saved shop-web-1.log"
    And when the file cannot be written a toast says why

  Scenario: containers-logs-terminal-S31 Clear empties the view
    When the person presses Clear
    Then the list is empty, the match count and the pause note go away, and new lines still arrive

  Scenario: containers-logs-terminal-S32 A very long log stays fast
    Given the container wrote 50 000 lines
    Then the list draws only the rows in view, keeps the newest 10 000 lines
    And a note says that older lines were left out

  Scenario: containers-logs-terminal-S33 The stream ends or breaks
    Given the container stops
    Then a note says "The container stopped" and Reconnect appears
    When the stream fails
    Then an error screen shows the problem in plain words with Try Again
    And Reconnect and Try Again start the stream again after the last line

  Scenario: containers-logs-terminal-S34 A container with no output yet
    Given the container has written nothing
    Then the tab says "No log output yet" while it waits for lines

  Scenario: containers-logs-terminal-S35 Keyboard
    Then Command-F focuses the search, Command-G and Shift-Command-G step through matches, Command-K clears the view, Command-S saves

Feature: Terminal tab

  Scenario: containers-logs-terminal-S36 Opening Terminal starts a shell in the container
    Given the container is running
    When the person opens the Terminal tab
    Then DeskTerminal's pane starts a session with "/bin/sh" in the container and the prompt shows

  Scenario: containers-logs-terminal-S37 Typing goes to the container
    When the person types "ls" and presses Return
    Then the container gets the keys and its answer shows in the terminal (the keys, copy, paste and font size are DeskTerminal's, see spec-terminal.md)

  Scenario: containers-logs-terminal-S38 Another container gets its own shell
    When the person chooses another container while the Terminal tab is open
    Then the old session closes and a new one starts in the new container (there is no shell picker: the shell is sh)

  Scenario: containers-logs-terminal-S39 Leaving the shell and coming back
    When the person types "exit"
    Then the terminal says the process exited and offers Reconnect (DeskTerminal)
    And a container that is not running shows "Start the container first" with Try Again, which reloads the list
    And when the container runs again the shell opens by itself

  Scenario: containers-logs-terminal-S40 Wrap and text size (parity C12)
    When the person chooses View > Wrap Log Lines (or the tab's Wrap switch, `logs-wrap`)
    Then long lines stop wrapping and the list scrolls sideways too; again, and they wrap
    When the person chooses View > Bigger Log Text (⌘+), Smaller Log Text (⌘-) or Actual Log Text Size (⌘0) on the Logs tab
    Then the log text grows or shrinks by 1 pt between 9 and 24, or goes back to 12
    And both are kept across launches in the app's settings suite
```

## Platform notes (the Rust app, Linux first)

- Platform note (S23, S24, S29, S40): the Logs and Terminal shortcuts use Ctrl on Linux and Windows and Command on macOS: Ctrl-F search, Ctrl-G and Shift-Ctrl-G next and previous, Shift-Ctrl-C copy all, Ctrl-C copy the selection, Ctrl-S save, Ctrl-K clear, Ctrl-+, Ctrl-- and Ctrl-0 text size.
- Platform note (terminal, S37): in the Terminal tab Ctrl-C belongs to the shell (it interrupts the program), so copy and paste are Shift-Ctrl-C and Shift-Ctrl-V on Linux and Windows; the text size keys are Shift-Ctrl-+, Shift-Ctrl-- and Shift-Ctrl-0. Shift-PageUp and Shift-PageDown scroll the scrollback.
- Platform note (S30): Save opens the system's file chooser (the portal dialog on Linux), which starts in the Downloads folder of the person.
- Platform note (S36): the shell is `sh` in every container; a container without `sh` shows the engine's refusal with Reconnect (S39).
