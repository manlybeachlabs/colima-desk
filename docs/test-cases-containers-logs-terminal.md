# Test cases: container Logs and Terminal tabs

Test names start with the case id (`S20_...`); the id of a case is `containers-logs-terminal-<Sxx>`. Reducer tests use `TestStore`; surfaces are snapshots (`swift run CastleUIRender --surface <id> --scenario busy-20 --appearance both`).

Folders: none (the case-id lint only knows ids of the form CASE-<AREA>-<n>; these cases use the spec ids)

| Id | Title | Priority | Test name |
|---|---|---|---|
| containers-logs-terminal-S20 | Open streams the tail and follows | P0 | `LogsFeatureTests.S20_opensAndStreamsTail` |
| containers-logs-terminal-S21 | New lines append while following | P0 | `LogsFeatureTests.S21_followAppendsNewLines` |
| containers-logs-terminal-S22 | Pause counts new lines, follow resumes | P0 | `LogsFeatureTests.S22_pauseCountsAndResumes` |
| containers-logs-terminal-S23 | Search finds and counts matches | P0 | `LogsFeatureTests.S23_searchCountsMatches` |
| containers-logs-terminal-S24 | Next and previous wrap | P0 | `LogsFeatureTests.S24_nextPreviousWrap` |
| containers-logs-terminal-S25 | No match state | P1 | `LogsFeatureTests.S25_noMatches` |
| containers-logs-terminal-S26 | Timestamps toggle changes text and copy | P1 | `LogsFeatureTests.S26_timestampsToggle` |
| containers-logs-terminal-S27 | stderr lines marked | P1 | `LogsFeatureTests.S27_stderrTag` |
| containers-logs-terminal-S28 | ANSI strip and render | P0 | `LogsFeatureTests.S28_ansiStripAndRuns` |
| containers-logs-terminal-S29 | Copy selection or all | P0 | `LogsFeatureTests.S29_copySelection` |
| containers-logs-terminal-S30 | Save to file, success and failure | P0 | `LogsFeatureTests.S30_saveToFile` |
| containers-logs-terminal-S31 | Clear view | P0 | `LogsFeatureTests.S31_clear` |
| containers-logs-terminal-S32 | Buffer capped at 10 000 lines | P0 | `LogsFeatureTests.S32_bufferCap` |
| containers-logs-terminal-S33 | Stream ended and failed, reconnect | P0 | `LogsFeatureTests.S33_endedFailedReconnect` |
| containers-logs-terminal-S33 | Leave the tab and come back: the stream starts again from the last line | P0 | `LogsFeatureTests.S33_leaveAndReturnRestartsStream` |
| containers-logs-terminal-S34 | Empty log state | P1 | `LogsFeatureTests.S34_emptyState` |
| containers-logs-terminal-S35 | Logs menu commands | P2 | `LogsFeatureTests.S35_commands` |
| containers-logs-terminal-S36 | Terminal opens with sh | P0 | `FixRoundTests.CASE_CTRLIST_24_terminalTab` |
| containers-logs-terminal-S37 | Typing writes to the session (DeskTerminal's own tests) | P0 | `FixRoundTests.CASE_CTRLIST_24_terminalTab` |
| containers-logs-terminal-S38 | Another container gets its own shell | P0 | `FixRoundTests.CASE_CTRLIST_21_switchKeepsTabAndStopsOldStreams` |
| containers-logs-terminal-S39 | Not running: Start the container first, Try Again | P0 | `FixRoundTests.CASE_CTRLIST_24_terminalTab` |
| containers-logs-terminal-S40 | View > Wrap Log Lines, Bigger / Smaller / Actual Log Text Size (⌘+ ⌘- ⌘0), kept across launches | P1 | `LogsFeatureTests.S40_wrapAndTextSize` |

## Rust app (v0.3): tests by case id

Reducer tests (`crates/desk_state/src/containers_tabs.rs`, `TcaStore`, on the fake world `busy-20`) and kit tests carry the case id in their names.

| Id | Rust test |
|---|---|
| containers-logs-terminal-S20, S21 | `containers_tabs::tests::logs_tests::s20_*`, `s21_*` |
| containers-logs-terminal-S22 to S29, S32, S34, S35, S40 | `castle_kit` log view tests (`log_view::tests`: following sticks to the bottom, search and next/previous wrap, ANSI runs, export, wrap and text size, empty and error states); the pictures `logs-paused`, `logs-search`, `logs-search-none`, `logs-no-timestamps`, `logs-no-wrap`, `logs-text-bigger`, `logs-colours`, `logs-colours-stripped`, `logs-empty` |
| containers-logs-terminal-S30 | `logs_tests::s30_save_writes_the_text_and_a_toast_says_where`, `s30_a_file_that_cannot_be_written_says_why` |
| containers-logs-terminal-S31 | `logs_tests::s31_clear_forgets_the_lines_and_the_resume_point` |
| containers-logs-terminal-S33 | `logs_tests::s33_*` (ended, failed, reconnect, resume after the last line) |
| containers-logs-terminal-S36, S38, S39 | `terminal_tests::s36_*`, `s38_*`, `s39_*` |
| containers-logs-terminal-S37 | `castle_kit` terminal tests (typing, keys and paste reach the session) |
| flow | `Scripts/ui/rs-flows/containers-tabs-main.json` (Logs, Terminal, Stats, Files by test id) |
