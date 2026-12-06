# Test cases: Migrate from Docker Desktop (D-042, parity C17)

Folders: FeatureMigrateTests

Test names start with the case id (`CASE_MIG_<nn>_`); `CASE-MIG-<n>` covers spec scenario `migrate-S<n>` in `docs/spec-migrate.md`. The
reducer runs in `TestStore`; the plan in `DeskKitTests/MigrationPlanTests`; the copy over two fake engines in
`DeskEngineTests/MigrationIntegrationTests` (the private env's `default` and a Docker Desktop stand-in, `fake-dockerd --scenario docker-desktop`);
the look in the `migrate.*` surfaces (light and dark); the live flows over the fakes `migrate`, `migrate-not-running`, `migrate-fail-one`
(`FAKE_DOCKER_DESKTOP=1|stopped`, `FAKE_DOCKER_DESKTOP_FAIL=<name>`).

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-MIG-01 | migrate-S01 | Not installed, not running, Check Again; the context and its socket | P0 | `CASE_MIG_01_notInstalledAndNotRunning`, `CASE_MIG_01_contextAndSocket`, flow `migrate-not-running`, surfaces `migrate.not-installed`, `migrate.not-running` |
| CASE-MIG-02 | migrate-S02 | The target: docker's machine, else default; none running | P1 | `CASE_MIG_02_noMachineAndDefaultTarget`, flow `migrate` |
| CASE-MIG-03 | migrate-S03 | The plan: order, skips by name, warnings; the switches | P0 | `CASE_MIG_03_planOrderSkipsAndWarnings`, `CASE_MIG_03_kindsChosen`, `CASE_MIG_03_choose`, surface `migrate.choose` |
| CASE-MIG-04 | migrate-S04 | Copy: image stream (amd64 kept), volume through helpers, containers re-created stopped with Compose labels and network; Docker Desktop unchanged | P0 | `CASE_MIG_04_imagesStreamVolumesAndContainers`, `CASE_MIG_04_copyAllThenDone`, flow `migrate`, surface `migrate.copying` |
| CASE-MIG-05 | migrate-S05/S06 | Cancel between items; one item fails, no half-made volume | P0 | `CASE_MIG_05_cancelBetweenItems`, `CASE_MIG_05_oneItemFails`, flow `migrate-fail-one`, surface `migrate.cancelled` |
| CASE-MIG-06 | migrate-S06 | The failure listed in plain words | P1 | `CASE_MIG_06_oneFails`, surface `migrate.failed-one` |
| CASE-MIG-07 | migrate-S03/S04/S07 | The words | P2 | `CASE_MIG_07_words`, surface `migrate.done` |
| CASE-MIG-08 | migrate-S08 | The surfaces, light and dark | P2 | `CASE_MIG_08_surfaces` |
| CASE-MIG-09 | migrate-S06 | A failed item says the cause in plain words and what to do (disk full, file too large, Docker Desktop stopped, name taken; else Docker's message), Docker's message under Details (EV3-05) | P1 | `CASE_MIG_09_failureInPlainWords`, surfaces `migrate.failed-one`, `migrate.failed-one-details`, flow `migrate-fail-one` |
| CASE-MIG-10 | migrate-S09 | Try Again copies the failed items only; the copied ones are not copied twice (EV3-05) | P1 | `CASE_MIG_10_tryAgainCopiesOnlyTheFailed`, flow `migrate-fail-one` |
