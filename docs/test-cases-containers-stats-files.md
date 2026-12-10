# Test cases: container Stats and Files tabs

Test names start with the case id. Reducer tests use `TestStore`; surfaces are snapshots (`swift run CastleUIRender --surface <id>`).

Folders: none (FeatureContainersTests is already covered by docs/test-cases-containers-list.md; these cases use the spec ids)

| Id | Title | Priority | Test name |
|---|---|---|---|
| containers-stats-files-S40 | Loading until the first sample | P0 | `StatsFeatureTests.S40_loadingUntilFirstSample` |
| containers-stats-files-S41 | Current values of the four cards | P0 | `StatsFeatureTests.S41_currentValues` |
| containers-stats-files-S42 | Window keeps two minutes | P0 | `StatsFeatureTests.S42_windowKeepsTwoMinutes` |
| containers-stats-files-S43 | Speeds from totals, never negative | P0 | `StatsFeatureTests.S43_ratesFromTotals` |
| containers-stats-files-S44 | Group sums its members | P0 | `StatsFeatureTests.S44_groupSumsMembers` |
| containers-stats-files-S45 | Stopped container has no stream | P1 | `StatsFeatureTests.S45_notRunning`, `DetailThroughListTests.S45_notRunningThroughTheList` (from the list, a stopped container) |
| containers-stats-files-S46 | Error and Try Again | P1 | `StatsFeatureTests.S46_errorAndRetry` |
| containers-stats-files-S47 | Pause and resume | P1 | `StatsFeatureTests.S47_pauseResume` |
| containers-stats-files-S48 | Leaving stops the stream | P1 | `StatsFeatureTests.S48_leavingStops` |
| containers-stats-files-S49 | Long names and big groups | P2 | `StatsFeatureTests.S49_longNamesAndBigGroups` |
| containers-stats-files-S50 | Top folder, folders first; listed through ArchiveClient.listing, a truncated scan shows a note | P0 | `FilesFeatureTests.S50_topFolderFoldersFirst`, `FilesFeatureTests.S50_listingFromArchiveListingWithTruncatedNote` |
| containers-stats-files-S51 | A folder opens in place (read once), closes, a link navigates and Up leads back | P0 | `FilesFeatureTests.S51_folderOpensInPlace`, flow `containers-stats-files` |
| containers-stats-files-S52 | Sort by name, size, modified | P1 | `FilesFeatureTests.S52_sorting` |
| containers-stats-files-S53 | Empty folder | P1 | `FilesFeatureTests.S53_emptyFolder` |
| containers-stats-files-S54 | Text preview | P0 | `FilesFeatureTests.S54_textPreview` |
| containers-stats-files-S55 | No preview for binary or big | P1 | `FilesFeatureTests.S55_noPreview` |
| containers-stats-files-S56 | Download to Downloads | P0 | `FilesFeatureTests.S56_download` |
| containers-stats-files-S57 | Copy path | P0 | `FilesFeatureTests.S57_copyPath` |
| containers-stats-files-S58 | Listing error and Try Again | P1 | `FilesFeatureTests.S58_listingError` |
| containers-stats-files-S59 | Long names, many rows, links, commands | P2 | `FilesFeatureTests.S59_longNamesManyRowsCommands` |
| containers-stats-files-S60 | Sample Disk I/O series is plausible (not a square wave) | P2 | `StatsFeatureTests.S60_sampleDiskSeriesIsSmooth` |
| containers-stats-files-S61 | Up and the path bar stop at the browser's root (/volume for a volume, / for a container) | P1 | `FilesFeatureTests.S61_upStopsAtTheRoot` |
| containers-stats-files-S62 | Date Modified is absolute, never "in …" (a date at or after now included) | P1 | `FilesFeatureTests.S62_datesAreAbsolute` |
| containers-stats-files-S63 | Copy Path, Download, Open in Terminal in the row menu and the toolbar's ⋯ | P1 | `FilesFeatureTests.S63_openInTerminalAsksThePage`, flow `containers-stats-files` |
| containers-stats-files-S64 | Image and volume Files trees on the in-memory world | P1 | `FilesFeatureTests.S64_fakeWorldServesScratchAndHelperTrees`, flows `images`, `volumes-import` (`--backend fake`) |

## Rust app (v0.3): tests by case id

Reducer tests are in `crates/desk_state/src/containers_tabs.rs` (`stats_tests`, `files_tests`, `TcaStore`, fake world `busy-20`), view helpers in `crates/desk_ui/src/containers/tabs/`.

| Id | Rust test |
|---|---|
| containers-stats-files-S40 to S48 | `stats_tests::s40_*` to `s48_*` |
| containers-stats-files-S41 (MB below 1 GB) | `tabs::stats::tests::memory_is_in_mb_below_one_gb` |
| containers-stats-files-S49, S60 | pictures `stats-long-name`, `stats-live` (the charts come from invented, smooth readings) |
| containers-stats-files-S50 to S58, S61, S63 | `files_tests::s50_*` to `s63_*` |
| containers-stats-files-S59 | pictures `files-long-names`, `files-many-rows`; `castle_kit` file browser tests |
| containers-stats-files-S62 | `tabs::common::tests::s62_dates_are_absolute_and_unknown_is_a_dash` |
| flow | `Scripts/ui/rs-flows/containers-tabs-main.json` |
