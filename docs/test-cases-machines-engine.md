# Test cases: machines engine

Test names start with the case id. Golden files: `Tests/DeskEngineTests/Colima/Golden`. Integration against the fakes: `ColimaIntegrationTests`. CLI flow: `Scripts/e2e/flows/machines-engine.yaml`.

Case ids are `CASE-COLIMA-nn` (the lint pattern); `nn` is the number of the spec scenario `machines-engine-Snn`. The `Folders:` line stays out on purpose: `DeskEngineTests` is one folder shared by every engine job, so only the `Colima*` files follow the rule.

| Case | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-COLIMA-01 | machines-engine-S01 | Every machine is listed | P0 | `CASE_COLIMA_01_testListParsesEveryMachine` |
| CASE-COLIMA-02 | machines-engine-S02 | No machine yet | P0 | `CASE_COLIMA_02_testListEmpty` |
| CASE-COLIMA-03 | machines-engine-S03 | Colima is not installed | P0 | `CASE_COLIMA_03_testNotInstalled` |
| CASE-COLIMA-04 | machines-engine-S04 | The colima executable is found | P0 | `CASE_COLIMA_04_testLocatorOrder` |
| CASE-COLIMA-05 | machines-engine-S05 | A running machine's status | P0 | `CASE_COLIMA_05_testStatusRunning` |
| CASE-COLIMA-06 | machines-engine-S06 | A stopped machine's status | P0 | `CASE_COLIMA_06_testStatusNotRunning` |
| CASE-COLIMA-07 | machines-engine-S07 | The version | P1 | `CASE_COLIMA_07_testVersion` |
| CASE-COLIMA-08 | machines-engine-S08 | Start shows progress | P0 | `CASE_COLIMA_08_testStartProgress` |
| CASE-COLIMA-09 | machines-engine-S09 | Stop, and force stop | P0 | `CASE_COLIMA_09_testStopForce` |
| CASE-COLIMA-10 | machines-engine-S10 | Restart | P1 | `CASE_COLIMA_10_testRestart` |
| CASE-COLIMA-11 | machines-engine-S11 | Create passes every field as a flag | P0 | `CASE_COLIMA_11_testCreateFlags` |
| CASE-COLIMA-12 | machines-engine-S12 | Edit restarts with the new flags | P0 | `CASE_COLIMA_12_testEditStopsThenStarts` |
| CASE-COLIMA-13 | machines-engine-S13 | Delete | P0 | `CASE_COLIMA_13_testDeleteFlags` |
| CASE-COLIMA-14 | machines-engine-S14 | A failing command explains itself | P0 | `CASE_COLIMA_14_testFailureMessage` |
| CASE-COLIMA-15 | machines-engine-S15 | A command that hangs ends | P1 | `CASE_COLIMA_15_timeout`, `CASE_COLIMA_15_timeoutKillsAChildThatIgnoresTerm`, `CASE_COLIMA_15_cancelKillsAChildThatIgnoresTerm` (the real runner) |
| CASE-COLIMA-16 | machines-engine-S16 | Usage of a running machine | P0 | `CASE_COLIMA_16_testUsageParse` |
| CASE-COLIMA-17 | machines-engine-S17 | Usage of a stopped machine | P1 | `CASE_COLIMA_17_testUsageStopped` |
| CASE-COLIMA-18 | machines-engine-S18 | The machine's configuration | P0 | `CASE_COLIMA_18_testConfigRead` |
| CASE-COLIMA-19 | machines-engine-S19 | A shell in the machine | P1 | `CASE_COLIMA_19_testShellSession` |
