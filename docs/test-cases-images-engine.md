# Test cases: images engine


Test names start with the case id. The lint `check-case-test-names` has no `Folders:` line here yet: its id format is `CASE-AREA-n`, not `images-engine-Sxx` (coordinator to align). Golden files: `Tests/DeskEngineTests/ImagesGolden/`. Integration against the fakes: `ImagesIntegrationTests`.

| Id | Title | Priority | Test name |
|---|---|---|---|
| images-engine-S01 | List shows in-use counts | P0 | `ImagesEngineTests.images_engine_S01_listCountsContainers` |
| images-engine-S02 | Dangling image has no tags | P0 | `ImagesEngineTests.images_engine_S02_dangling` |
| images-engine-S03 | Newest first | P1 | `ImagesEngineTests.images_engine_S03_newestFirst` |
| images-engine-S04 | Pull parameters | P0 | `ImagesEngineTests.images_engine_S04_pullParameters` |
| images-engine-S05 | Pull per layer progress | P0 | `ImagesEngineTests.images_engine_S05_pullLayers` |
| images-engine-S06 | Pull error in stream | P0 | `ImagesEngineTests.images_engine_S06_pullErrorInStream` |
| images-engine-S07 | Cancel closes | P1 | `ImagesEngineTests.images_engine_S07_pullCancel` |
| images-engine-S08 | Malformed reference refused | P0 | `ImagesEngineTests.images_engine_S08_badReference` |
| images-engine-S09 | Delete image (by reference: untags one tag of a multi-tag image) | P0 | `ImagesEngineTests.images_engine_S09_remove`, `ImagesEngineTests.images_engine_S09_removeUntagsByReference` |
| images-engine-S10 | In use without force | P0 | `ImagesEngineTests.images_engine_S10_removeInUse` |
| images-engine-S11 | Force delete | P0 | `ImagesEngineTests.images_engine_S11_removeForce` |
| images-engine-S12 | Missing image | P1 | `ImagesEngineTests.images_engine_S12_removeMissing` |
| images-engine-S13 | Prune dangling | P0 | `ImagesEngineTests.images_engine_S13_pruneDangling` |
| images-engine-S14 | Prune all | P0 | `ImagesEngineTests.images_engine_S14_pruneAll` |
| images-engine-S15 | Prune space freed | P0 | `ImagesEngineTests.images_engine_S15_pruneSpace` |
| images-engine-S16 | Search ranked | P1 | `ImagesEngineTests.images_engine_S16_searchRanked` |
| images-engine-S17 | Tags with platforms | P1 | `ImagesEngineTests.images_engine_S17_tags` |
| images-engine-S18 | Hub limits | P2 | `ImagesEngineTests.images_engine_S18_hubLimits` |
| images-engine-S19 | CLI flow | P0 | `Scripts/e2e/flows/images-engine.yaml` |
| images-engine-S20 | Refused pull keeps the registry text | P0 | `ImagesEngineTests.images_engine_S20_pullRefusedBeforeStream` |
| images-engine-S21 | Delete by id of a multi-tag image | P0 | `ImagesEngineTests.images_engine_S21_removeMultiTag` |
| images-engine-S22 | Tags list linux platforms only | P2 | `ImagesEngineTests.images_engine_S22_tagsLinuxOnly` |
| images-engine-S23 | Image prune asks first | P0 | `ImagesCommandTests.images_engine_S23_pruneAsksFirst` |
| images-engine-S24 | Pull fraction never goes back | P1 | `PullTrackerTests.images_engine_S24_pullFractionNeverGoesBack` |
| images-engine-S25 | One operation line per layer and status | P1 | `PullTrackerTests.images_engine_S25_pullLinesPerLayerStatus` |
| images-engine-S21 | (fake) dockerd refuses an id delete of a multi-tag image | P1 | `ImageDeleteTests.images_engine_S21_fakeRefusesIdDeleteOfMultiTagImage` |
| images-engine-S26 | The list never invents an architecture (m3-rev-3-03) | P1 | `ImagesEngineTests.images_engine_S26_architectureNotInventedByList` |
| images-engine-S27 | DESK_FAKE_HUB=canned serves a catalogue without the network (m3-rev-3-02) | P0 | `ImagesEngineTests.images_engine_S27_fakeHubCanned` |
| images-engine-S28 | DESK_FAKE_HUB=offline fails like no network | P1 | `ImagesEngineTests.images_engine_S28_fakeHubOffline` |
| images-engine-S29 | Image delete and prune get a long deadline (m3-rev-3-14) | P2 | `ImagesEngineTests.images_engine_S29_deleteAndPruneHaveLongDeadlines` |
| images-engine-S30 | The architecture comes from each image's inspect, once per image id; a failed inspect leaves it empty (parity I3) | P1 | `ImagesEngineTests.images_engine_S30_architectureFromInspectOnce` |
| images-engine-S31 | A load answer names the loaded images; its error line throws in plain words (parity I1) | P0 | `ImagesEngineTests.images_engine_S31_loadAnswer` |
