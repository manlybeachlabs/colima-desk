# Test cases: terminal view

Test names start with the case id. Reducer-free: DeskTerminal has no TCA (a model over a `TerminalSession`), tested as values, a scripted session and snapshots.

Folders: Sources/DeskTerminal, Tests/DeskTerminalTests

| Id | Title | Priority | Test name |
|---|---|---|---|
| terminal-S01 | Opens when the view has a size | P0 | `TerminalModelTests.S01_opensWithSize` |
| terminal-S02 | Output is forwarded in order | P0 | `TerminalModelTests.S02_outputInOrder` |
| terminal-S03 | Keystrokes reach the session | P0 | `TerminalModelTests.S03_keystrokesSent` |
| terminal-S04 | Resize is sent once per change | P0 | `TerminalModelTests.S04_resizeOncePerChange` |
| terminal-S05 | Exit shows code and Reconnect | P0 | `TerminalModelTests.S05_exitShowsCode` |
| terminal-S06 | Failure shows reason and Reconnect | P0 | `TerminalModelTests.S06_openFails` |
| terminal-S07 | Reconnect opens a fresh session | P0 | `TerminalModelTests.S07_reconnect` |
| terminal-S08 | Bigger text | P1 | `TerminalSettingsTests.S08_bigger` |
| terminal-S09 | Smaller text clamps | P1 | `TerminalSettingsTests.S09_smallerClamps` |
| terminal-S10 | Actual size | P1 | `TerminalSettingsTests.S10_reset` |
| terminal-S11 | Light theme colours | P1 | `TerminalThemeTests.S11_lightTheme` |
| terminal-S12 | Dark theme contrast | P1 | `TerminalThemeTests.S12_darkTheme` |
| terminal-S13 | Copy to pasteboard | P1 | `TerminalModelTests.S13_copy` |
| terminal-S14 | Paste is sent, bracketed on request | P1 | `TerminalModelTests.S14_paste` |
| terminal-S15 | Scrollback limit | P2 | `TerminalSettingsTests.S15_scrollback` |
| terminal-S16 | Clear | P2 | `TerminalModelTests.S16_clear` |
| terminal-S17 | Leaving closes the session | P0 | `TerminalModelTests.S17_closeOnLeave` |
| terminal-S18 | Long lines and many rows | P2 | `TerminalSnapshotTests.S18_longAndMany` |
| terminal-S19 | Ids and labels | P1 | `TerminalSnapshotTests.S19_idsPresent` |
