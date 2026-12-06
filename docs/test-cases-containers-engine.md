# Test cases: containers engine

Test names start with the case id (`S01_...`). Golden files: `Tests/DeskEngineTests/DockerGolden/`.

| Id | Title | Priority | Test name |
|---|---|---|---|
| containers-engine-S01 | Version negotiation (once per socket, single-flight) | P0 | `DockerTransportTests.S01_*` |
| containers-engine-S02 | Socket from the machine | P0 | `DockerTransportTests.S02_*`, `DockerIntegrationTests.S02_*` |
| containers-engine-S03 | Engine errors | P0 | `DockerTransportTests.S03_*` (404 code from the engine's wording, silent engine times out) |
| containers-engine-S04 | Framing | P0 | `DockerTransportTests.S04_*` |
| containers-engine-S05 | List with Compose labels | P0 | `DockerContainersTests.S05_*` |
| containers-engine-S06 | List mapping | P0 | `DockerContainersTests.S06_*` |
| containers-engine-S07 | Inspect | P0 | `DockerContainersTests.S07_*` |
| containers-engine-S08 | Actions | P0 | `DockerContainersTests.S08_*` |
| containers-engine-S09 | Remove | P0 | `DockerContainersTests.S09_*` |
| containers-engine-S10 | Compose project actions | P0 | `ProjectActionTests.S10_*` (order by depends_on or creation, skip same state, result per member), `ArchiveListTests.S16_*` |
| containers-engine-S11 | Multiplexed logs | P0 | `DockerContainersTests.S11_*` |
| containers-engine-S12 | Raw logs and options | P1 | `DockerContainersTests.S12_*` |
| containers-engine-S13 | Log cancel closes | P1 | `DockerContainersTests.S13_*` |
| containers-engine-S14 | Events | P1 | `DockerContainersTests.S14_*` |
| containers-engine-S15 | Exec session | P0 | `DockerContainersTests.S15_*` |
| containers-engine-S16 | Resize and exit code | P1 | `DockerContainersTests.S16_*` |
| containers-engine-S17 | CLI ls | P0 | `DockerCLITests.S17_*`, flow `containers-engine` |
| containers-engine-S18 | CLI actions | P0 | `DockerCLITests.S18_*`, flow |
| containers-engine-S19 | CLI logs and exec | P1 | `DockerCLITests.S19_*`, flow |
| containers-engine-S20 | containers, stats and files default `--machine` to the first running machine | P1 | `ContainersCommandTests.S20_*`, flow `containers-engine` |
| containers-engine-S21 | `containers kill --signal` | P1 | `ContainersCommandTests.S21_*`, flow `containers-engine` |
| containers-engine-S22 | A signal that is not KILL is sent, not "killed"; HUP leaves the container running | P1 | `EngineGoldenTests.killSignalsOnlyEndTheContainerWhenTheyEndAProcess`, flow `containers-engine` |
| containers-engine-S23 | A folder listing shows each entry once | P2 | `EngineStreamTests.archiveOfTheRootListsEachLinkOnce`, flow `stats-files-engine` |
| containers-engine-S30 | Create sends every spec field (`?name=&platform=`, body) | P0 | `DockerContainerCreateTests.S30_filledFormSendsEveryField`, `NewContainerEngineTests.createKeepsEveryField` |
| containers-engine-S31 | An empty form sends only the image | P1 | `DockerContainerCreateTests.S31_emptyFormSendsOnlyTheImage` |
| containers-engine-S32 | Remove after stop wins over a restart policy | P1 | `DockerContainerCreateTests.S32_removeAfterStopWinsOverRestartPolicy`, `NewContainerEngineTests.autoRemoveWithRestartIsRefused`, `NewContainerEngineTests.autoRemoveDeletesOnStop` |
| containers-engine-S33 | A missing image is pulled with the platform first | P0 | `DockerContainerCreateTests.S33_missingImageIsPulledWithThePlatformFirst` |
| containers-engine-S34 | A taken name is `.inUse` | P0 | `DockerContainerCreateTests.S34_takenNameIsInUse`, `NewContainerEngineTests.takenNameIs409` |
| containers-engine-S35 | An unknown image is `.imageNotFound` | P1 | `DockerContainerCreateTests.S35_unknownImageIsImageNotFound` |
| containers-engine-S36 | Exposed ports come from the image | P1 | `DockerContainerCreateTests.S36_exposedPortsComeFromTheImage`, `NewContainerEngineTests.imageInspectListsExposedPorts` |
