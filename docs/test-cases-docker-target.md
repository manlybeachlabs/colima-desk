# Test cases: the docker target (T7)

Test names start with the case id; `nn` is the number of the spec scenario `docker-target-Snn` (docs/spec-docker-target.md). Live flow
over the fakes: `Scripts/ui/flows/docker-target.sh` (Use default, stop, start, Kubernetes on and off, another context).

| Case | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-DTGT-01 | docker-target-S01 | The choice rules | P0 | `CASE_DTGT_01_adoptRules` |
| CASE-DTGT-02 | docker-target-S02 | The write-back rule | P0 | `CASE_DTGT_02_restoreRules` |
| CASE-DTGT-03 | docker-target-S03 | Words name only Colima machines; the log line | P0 | `CASE_DTGT_03_wordsAndLog` |
| CASE-DTGT-04 | docker-target-S04 | --activate only for the chosen machine | P0 | `CASE_DTGT_04_activateFlag` |
| CASE-DTGT-05 | docker-target-S05 | The context written back as Colima writes it; the choice survives a settings save | P0 | `CASE_DTGT_05_restoreContextAndChoice` |
| CASE-DTGT-06 | docker-target-S06 | Every switch stores the choice | P0 | `CASE_DTGT_06_switchStoresChoice` |
| CASE-DTGT-07 | docker-target-S07 | Start, restart and edit (Kubernetes on and off) of the chosen machine activate; others do not | P0 | `CASE_DTGT_07_activateOnlyTheChosen` |
| CASE-DTGT-08 | docker-target-S08 | The chosen machine's stop keeps the choice and writes the context back | P0 | `CASE_DTGT_08_stopKeepsTheChoice` |
| CASE-DTGT-09 | docker-target-S09 | Deleting the chosen machine clears the choice | P0 | `CASE_DTGT_09_deleteClearsTheChoice` |
| CASE-DTGT-10 | docker-target-S10 | A create with docker commands checked is a choice | P1 | `CASE_DTGT_10_createWithActivateIsAChoice` |
| CASE-DTGT-11 | docker-target-S11 | The app switches when Colima did not | P1 | `CASE_DTGT_11_switchesWhenColimaDidNot` |
| CASE-DTGT-12 | docker-target-S12 | At launch the stopped chosen machine's context comes back; Start offered | P0 | `CASE_DTGT_12_launchRestoresTheContext` |
| CASE-DTGT-13 | docker-target-S13 | A change outside the app replaces the choice | P0 | `CASE_DTGT_13_outsideChangeReplacesTheChoice` |
| CASE-DTGT-14 | docker-target-S14 | The app's own stop keeps the choice and says docker waits | P0 | `CASE_DTGT_14_stopKeepsTheChoice` |
| CASE-DTGT-15 | docker-target-S15 | Machines detail and delete words | P1 | `CASE_DTGT_15_detailAndDeleteWords` |
| CASE-DTGT-16 | docker-target-S16 | Commands waiting and the socket line | P1 | `CASE_DTGT_16_commandsWaitingAndSocketLine` |
