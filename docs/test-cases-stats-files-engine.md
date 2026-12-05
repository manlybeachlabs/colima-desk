# Test cases: stats and files engine

Test names start with the case id. Unit tests run on recorded fake output (golden files in `Tests/DeskEngineTests/Golden`); `Stats Integration` tests run against the running fake Docker Engine (skipped when `DESK_FAKE_DOCKER_SOCKET` is not set); the CLI flow is `Scripts/e2e/flows/stats-files-engine.yaml`.

| Id | Title | Priority | Test name |
|---|---|---|---|
| stats-files-engine-S01 | CPU percent from two readings | P0 | `StatsParserTests.S01_cpuFromDeltas` |
| stats-files-engine-S02 | First sample has CPU 0 | P0 | `StatsParserTests.S02_firstSampleZeroCPU` |
| stats-files-engine-S03 | Memory leaves out cache (v1 and v2) | P0 | `StatsParserTests.S03_memoryWithoutCache` |
| stats-files-engine-S04 | Network sums interfaces | P0 | `StatsParserTests.S04_networkSums` |
| stats-files-engine-S05 | Block I/O sums | P0 | `StatsParserTests.S05_blockSums` |
| stats-files-engine-S06 | Stream yields a sample per second (fake) | P0 | `StatsIntegrationTests.S06_streamSamples` |
| stats-files-engine-S07 | Stopped container zeros | P1 | `StatsIntegrationTests.S07_stoppedZeros` |
| stats-files-engine-S08 | Unknown container error | P0 | `StatsIntegrationTests.S08_unknownContainer` |
| stats-files-engine-S09 | Machine totals | P1 | `StatsParserTests.S09_totals` |
| stats-files-engine-S10 | Folder lists entries | P0 | `ArchiveListTests.S10_listFolder` |
| stats-files-engine-S11 | Folders first then names | P1 | `ArchiveListTests.S11_sorting` |
| stats-files-engine-S12 | File read as bytes | P0 | `ArchiveReadTests.S12_readFile` |
| stats-files-engine-S13 | Large file stops at the limit | P0 | `ArchiveReadTests.S13_limit` |
| stats-files-engine-S14 | Reading a folder refused | P1 | `ArchiveReadTests.S14_folderRefused` |
| stats-files-engine-S15 | Missing path reported | P0 | `ArchiveReadTests.S15_notFound` |
| stats-files-engine-S16 | Link shows target | P2 | `ArchiveListTests.S16_linkTarget` |
| stats-files-engine-S17 | Long names, padding, small pieces | P0 | `ArchiveTarReaderTests.S17_longNamesAndPieces` |
| stats-files-engine-S18 | cdesk stats table and JSON | P0 | `StatsFilesCommandTests.S18_statsOutput` |
| stats-files-engine-S19 | cdesk files ls and cat | P0 | `StatsFilesCommandTests.S19_filesOutput` |
| stats-files-engine-S20 | One copy of the stats totals (`ContainerStats.total(of:)`) used by engine and CLI | P2 | `StatsParserTests.S09_*`, `StatsFilesCommandTests.S18_statsOutput` |
