# Test cases: volumes and networks engine

Folders: Tests/DeskEngineTests/Volumes*, Tests/DeskEngineTests/Networks*, Tests/DeskCLITests/VolumesCommand*, Tests/DeskCLITests/NetworksCommand*

| Id | Title | Priority | Test name |
|---|---|---|---|
| volumes-networks-engine-S01 | List volumes with sizes and users | P0 | `VolumesEngineTests.S01_listWithSizesAndUsers` |
| volumes-networks-engine-S02 | Size unknown | P1 | `VolumesEngineTests.S02_sizeUnknown` |
| volumes-networks-engine-S03 | Create a volume | P0 | `VolumesEngineTests.S03_create` |
| volumes-networks-engine-S04 | Remove a volume | P0 | `VolumesEngineTests.S04_remove` |
| volumes-networks-engine-S05 | Remove a volume in use | P0 | `VolumesEngineTests.S05_removeInUse` |
| volumes-networks-engine-S06 | Remove a missing volume | P1 | `VolumesEngineTests.S06_removeMissing` |
| volumes-networks-engine-S07 | Prune volumes | P0 | `VolumesEngineTests.S07_prune` |
| volumes-networks-engine-S08 | List networks | P0 | `NetworksEngineTests.S08_list` |
| volumes-networks-engine-S09 | Inspect a network | P1 | `NetworksEngineTests.S09_inspect` |
| volumes-networks-engine-S10 | Create a network | P0 | `NetworksEngineTests.S10_create` |
| volumes-networks-engine-S11 | Remove a network | P0 | `NetworksEngineTests.S11_remove` |
| volumes-networks-engine-S12 | Built-in networks stay | P0 | `NetworksEngineTests.S12_builtInRefused` |
| volumes-networks-engine-S13 | Network in use | P1 | `NetworksEngineTests.S13_inUse` |
| volumes-networks-engine-S14 | Prune networks | P0 | `NetworksEngineTests.S14_prune` |
| volumes-networks-engine-S15 | Volumes table and JSON | P0 | `VolumesCommandTests.S15_tableAndJSON` |
| volumes-networks-engine-S16 | Volume commands | P0 | `VolumesCommandTests.S16_commands` |
| volumes-networks-engine-S17 | Networks table, inspect, create, rm | P0 | `NetworksCommandTests.S17_commands` |
| volumes-networks-engine-S18 | Errors | P1 | `NetworksCommandTests.S18_errors` |
| volumes-networks-engine-S19 | Names with odd characters | P1 | `VolumesEngineTests.S19_escaping` |

Integration (fakes): `VolumesNetworksIntegrationTests`; CLI flow: `Scripts/e2e/flows/volumes-networks-engine.yaml`.
