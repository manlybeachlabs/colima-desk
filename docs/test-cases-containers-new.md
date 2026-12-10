# Test cases: New Container and New Network

Folders: none (FeatureContainersTests and FeatureNetworksTests are covered by their page case files; these cases use the spec ids)

| Id | Title | Priority | Test name |
|---|---|---|---|
| containers-new-S01 | Create is off until the image passes | P0 | `NewContainerTests.S01_createIsOffUntilTheImagePasses` |
| containers-new-S02 | A filled form gives the spec | P0 | `NewContainerTests.S02_filledFormBuildsTheSpec` |
| containers-new-S03 | Remove after stop turns the restart policy off | P0 | `NewContainerTests.S03_removeAfterStopTurnsRestartPolicyOff` |
| containers-new-S04 | Create & Start sends the spec then starts | P0 | `NewContainerTests.S04_createAndStartSendsTheSpecThenStarts`, flow `containers-new` |
| containers-new-S05 | Create does not start | P0 | `NewContainerTests.S05_createDoesNotStart` |
| containers-new-S06 | A taken name shows under Name | P0 | `NewContainerTests.S06_takenNameShowsUnderName`, surface `containers.new-name-taken` |
| containers-new-S07 | Missing image pulled first, bytes summed | P0 | `NewContainerTests.S07_missingImagePullsWithBytesThenCreates`, surface `containers.new-pulling` |
| containers-new-S08 | Start failure keeps the sheet; Try Again | P0 | `NewContainerTests.S08_startFailureKeepsTheSheetThenTryAgain`, surface `containers.new-failed` |
| containers-new-S09 | Close after a start failure keeps the container | P1 | `NewContainerTests.S09_closeAfterStartFailureKeepsTheContainer` |
| containers-new-S10 | The image fills ports until edited | P1 | `NewContainerTests.S10_imageFillsPortsUntilEdited` |
| containers-new-S11 | Env paste splits; empty port row blocks | P1 | `NewContainerTests.S11_pasteOfEnvLinesSplits` |
| containers-new-S12 | Cancel stops a pull | P1 | `NewContainerTests.S12_cancelStopsAPullAndKeepsTheSheet` |
| containers-new-S13 | Words and shell split | P2 | `NewContainerTests.S13_wordsAndShellSplit`, surfaces `containers.new-empty`, `containers.new-filled` |
| containers-new-S14 | Stopped machine offers Start in place | P1 | `NewContainerTests.S14_stoppedMachineOffersStartInPlace` |
| containers-new-S15 | The in-process world creates and starts from the sheet (World+NewContainer, World.clients) | P1 | `NewContainerTests.S15_inProcessWorldCreatesFromTheSheet` |
| containers-new-S16 | Typing the image never searches Docker Hub; no suggestion list (owner review 5, T7) | P1 | `NewContainerTests.S16_typingTheImageNeverSearchesDockerHub`, flow `containers-new` |
| containers-new-S20 | New Network Advanced fields in the spec | P0 | `CreateNetworkTests.S20_advancedFieldsGoInTheSpec`, flow `networks-create`, surface `networks.create-sheet-advanced` |
| containers-new-S21 | Bad subnet keeps Create off | P0 | `CreateNetworkTests.S21_badSubnetKeepsCreateOff`, surface `networks.create-sheet-bad-subnet` |
| containers-new-S22 | Plain network uses the plain create | P1 | `CreateNetworkTests.S22_plainNetworkUsesThePlainCreate` |
| containers-new-S23 | New Network words | P2 | `CreateNetworkTests.S23_words` |
| containers-new-S24 | The footer shows pull bytes, Creating…, Starting… | P1 | `containers_new_s24_*` |
| containers-new-S25 | The sheet names the target it runs on | P2 | `containers_new_s25_*` |
| containers-new-S26 | The sheet opens as a presentation; submit and Cancel stop the pull (exhaustive `TcaStore`) | P1 | `containers_new_s26_*` |
| containers-new-S27 | Create & Start selects the new container while it starts | P2 | `containers_new_s27_*` |
| containers-new-S28 | A port row has a tcp/udp choice that reaches the spec | P1 | `containers_new_s28_*` |
| containers-new-S29 | The sheet draws its rows, pop-ups and help button | P1 | `containers_new_s29_*` |
