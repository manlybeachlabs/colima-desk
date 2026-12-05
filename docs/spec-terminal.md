# Spec: terminal view (DS-T3)

`DeskTerminal`: a SwiftUI view that draws a `TerminalSession` (output in, keystrokes and size out) with SwiftTerm. Used by the Containers page (Terminal tab) and the Machines page (Shell). Ids `terminal-S01` to `S19`. Control ids: `terminal-view`, `terminal-status`, `terminal-reconnect`, `terminal-copy`, `terminal-paste`, `terminal-clear`, `terminal-font-bigger`, `terminal-font-smaller`, `terminal-font-reset`.

```gherkin
Feature: Terminal view

  Scenario: terminal-S01 A shell opens when the view first has a size
    Given a container that runs
    When the terminal view appears and gets its size
    Then a session opens with that size and its first output (banner and prompt) shows

  Scenario: terminal-S02 Output is drawn as it arrives
    Given an open terminal
    When the session sends more output
    Then the view shows it in order, and "terminal-status" stays hidden

  Scenario: terminal-S03 Typing goes to the session
    Given an open terminal
    When the person types "ls" and Return
    Then the session receives those keystrokes and its echo shows

  Scenario: terminal-S04 Resizing the window resizes the session
    Given an open terminal of 80 by 24
    When the person makes the window wider
    Then the session is told the new columns and rows once per change

  Scenario: terminal-S05 The shell ends
    Given an open terminal
    When the person runs "exit"
    Then the status line says "Process exited with code 0." and offers Reconnect

  Scenario: terminal-S06 The shell cannot open
    Given a container that is stopped
    When the terminal view asks for a session
    Then the status line says "Could not open a shell: " with the reason, and offers Reconnect

  Scenario: terminal-S07 Reconnect opens a fresh session
    Given an ended terminal
    When the person presses the Reconnect button (no key: Command-R refreshes the page, Command-Shift-R restarts)
    Then a new session opens at the last size and the screen starts clean

  Scenario: terminal-S08 Larger text
    Given the font size is 13
    When the person presses "Bigger text" (Command-Option-plus)
    Then the font size is 14 and the grid is recalculated

  Scenario: terminal-S09 Smaller text stops at the limit
    Given the font size is 9
    When the person presses "Smaller text" (Command-Option-minus)
    Then the font size stays 9 and the button is dimmed

  Scenario: terminal-S10 Actual size
    Given the font size is 18
    When the person presses "Actual size" (Command-Option-0)
    Then the font size is 13

  Scenario: terminal-S11 Light theme
    Given the app is in light appearance
    Then the terminal uses the Castle card colour as background, the text colour as text, and Castle status colours for the 16 ANSI colours

  Scenario: terminal-S12 Dark theme
    Given the app is in dark appearance
    Then the terminal uses the dark Castle colours, and text keeps 4.5 to 1 against the background

  Scenario: terminal-S13 Copy
    Given some selected text
    When the person presses Copy (Command-C)
    Then the text is on the pasteboard and the Copy button says "Copied"

  Scenario: terminal-S14 Paste
    Given text on the pasteboard
    When the person presses Paste (Command-V)
    Then the text is sent to the session as typed input (bracketed when the shell asks for it)

  Scenario: terminal-S15 Scrollback
    Given a session that prints 5000 lines
    Then the person can scroll back through the last 10000 lines and the oldest lines beyond that are dropped

  Scenario: terminal-S16 Clear
    Given a screen full of output
    When the person presses Clear (Command-Option-K)
    Then the screen and scrollback are empty and the prompt is requested again

  Scenario: terminal-S17 Leaving closes the session
    Given an open terminal
    When the view disappears
    Then the session is closed and no more output is drawn

  Scenario: terminal-S18 Long lines and many rows
    Given output with a very long line and a long list
    Then lines wrap at the window width and the view stays responsive

  Scenario: terminal-S19 Every control has an id and a label
    Given the terminal view
    Then the view and each control carry the ids listed above and a VoiceOver label
```
