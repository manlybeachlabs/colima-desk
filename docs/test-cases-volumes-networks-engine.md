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
| volumes-networks-engine-S20 | Volume in use names the containers | P1 | `VolumesEngineTests.S20_removeInUseNamesContainers` |
| volumes-networks-engine-S21 | Missing volume has a hint | P1 | `VolumesEngineTests.S21_removeMissingHasHint` |
| volumes-networks-engine-S22 | Missing network has a hint | P1 | `NetworksEngineTests.S22_notFoundHasHint` |
| volumes-networks-engine-S23 | Built-in network refused before any request | P1 | `NetworksEngineTests.S23_builtInSendsNothing` |
| volumes-networks-engine-S24 | Prune asks first (--force, --yes, --json) | P0 | `VolumesCommandTests.S24_pruneAsksFirst` |
| volumes-networks-engine-S25 | Default machine is the first running | P0 | `VolumesCommandTests.S25_defaultIsFirstRunningMachine` |
| volumes-networks-engine-S26 | networks prune command | P0 | `NetworksCommandTests.S26_pruneCommand` |
| volumes-networks-engine-S27 | A network in use is refused with the container names, not the engine text (m3-rev-3-05) | P0 | `NetworksEngineTests.volumes_networks_engine_S27_inUseNamesTheContainers` |
| volumes-networks-engine-S28 | The in-use sentence cuts a long list after three | P2 | `NetworksEngineTests.volumes_networks_engine_S28_inUseSentenceCutsLongLists` |
| volumes-networks-engine-S29 | Networks list in natural order (m3-rev-3-08) | P2 | `NetworksEngineTests.volumes_networks_engine_S29_naturalOrder` |
| volumes-networks-engine-S30 | `volumes create` shares the GUI's name rule; a taken name changes nothing (m3-rev-3-07) | P1 | `VolumesCommandTests.S30_volumeNameRuleIsShared` |

Integration (fakes): `VolumesNetworksIntegrationTests`; CLI flow: `Scripts/e2e/flows/volumes-networks-engine.yaml`.
| volumes-networks-engine-S31 | Network create body with IPv6 and subnet | P0 | `DockerNetworkCreateTests.S31_bodyWithIPv6AndSubnet`, `NewContainerEngineTests.networkKeepsSubnetAndIPv6` |
| volumes-networks-engine-S32 | A plain network leaves IPAM to Docker | P1 | `DockerNetworkCreateTests.S32_plainBodyLeavesIPAMToDocker` |
| volumes-networks-engine-S33 | IPv4 CIDR check | P1 | `DockerNetworkCreateTests.S33_cidrCheck` |
| volumes-networks-engine-S34 | Create with the spec posts then inspects | P1 | `DockerNetworkCreateTests.S34_createWithSpecPostsThenInspects` |
