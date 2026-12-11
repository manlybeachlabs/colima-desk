# Test cases: Volumes page

Test names start with the case id with underscores (`volumes_S01_...`). Reducer tests use `TestStore`; the snapshot surfaces are listed at the end.

| Id | Title | Priority | Test name |
|---|---|---|---|
| volumes-S01 | Loading then list | P0 | `VolumesFeatureTests.volumes_S01_loadsList` |
| volumes-S02 | Row content and sort | P0 | `VolumesFeatureTests.volumes_S02_rowsSortedWithUsage` |
| volumes-S03 | Search filter and no match | P1 | `VolumesFeatureTests.volumes_S03_searchFilters` |
| volumes-S04 | Empty machine | P0 | `VolumesFeatureTests.volumes_S04_emptyState` |
| volumes-S05 | Error and Try Again | P0 | `VolumesFeatureTests.volumes_S05_errorAndRetry` |
| volumes-S06 | Select shows details | P0 | `VolumesFeatureTests.volumes_S06_selectShowsDetails` |
| volumes-S07 | Close panel clears selection | P1 | `VolumesFeatureTests.volumes_S07_closeClearsSelection` |
| volumes-S08 | New Volume sheet opens | P0 | `VolumesFeatureTests.volumes_S08_sheetOpens` |
| volumes-S09 | Name validation | P0 | `VolumesFeatureTests.volumes_S09_nameValidation` |
| volumes-S10 | Create adds and selects | P0 | `VolumesFeatureTests.volumes_S10_createAddsAndSelects` |
| volumes-S11 | Create failure keeps sheet | P1 | `VolumesFeatureTests.volumes_S11_createFailureKeepsSheet` |
| volumes-S12 | Delete unused with confirm | P0 | `VolumesFeatureTests.volumes_S12_deleteUnused` |
| volumes-S13 | Cancel delete | P1 | `VolumesFeatureTests.volumes_S13_cancelDelete` |
| volumes-S14 | Delete in use blocked | P0 | `VolumesFeatureTests.volumes_S14_deleteInUseBlocked` |
| volumes-S15 | Prune frees space | P0 | `VolumesFeatureTests.volumes_S15_pruneFreesSpace` |
| volumes-S16 | Nothing to prune | P1 | `VolumesFeatureTests.volumes_S16_nothingToPrune` |
| volumes-S17 | Copy mountpoint | P1 | `VolumesFeatureTests.volumes_S17_copyMountpoint` |
| volumes-S18 | Show container navigates | P1 | `VolumesFeatureTests.volumes_S18_showContainer` |
| volumes-S19 | Machine switch reloads | P1 | `VolumesFeatureTests.volumes_S19_machineSwitchReloads` |

## Extra reducer checks (no scenario of their own)

| Id | Title | Priority | Test name |
|---|---|---|---|
| volumes-S02 | Size and count words | P2 | `VolumesFeatureTests.volumes_S02_sizeWords` |
| volumes-S12 | Delete failure toasts the reason | P1 | `VolumesFeatureTests.volumes_S12_deleteFailureShowsReason` |
| volumes-S15 | Prune failure toasts the reason | P1 | `VolumesFeatureTests.volumes_S15_pruneFailureShowsReason` |
| volumes-S10 | Toast clears itself | P2 | `VolumesFeatureTests.volumes_S10_toastClears` |
| volumes-S22 | The machine stops under the open page: no error while Docker refuses, engine-off state once the shell sees the stop (m3-rev-3-01, r4-01) | P0 | `volumes_S22_machineStopsUnderTheOpenPage` |
| volumes-S23 | Refresh Volumes: a View-menu command and a toolbar button (m3-rev-3-09) | P1 | `volumes_S23_refreshMenuCommandReloads` |
| volumes-S24 | Start in place; New Volume words and row size (OrbStack) | P0 | `volumes_S24_startInPlaceAndNewVolumeWords` |
| volumes-S25 | Engine off: no machine cleared or stopped asks nothing; a machine that starts loads | P0 | `volumes_S19_noMachineShowsTheSharedEmptyState`, `volumes_S19_noMachineLooksAgainUntilTheMachineRuns` |
| volumes-S26 | The machines cannot be read (`.unavailable`): the page shows that error with Try Again (it reads the machines again), never nothing | P0 | `VolumesEngineUnavailableTests.volumes_S26_unavailableShowsTheMachinesError`, smoke `launch-error` |
| volumes-S27 | Import from File… makes the volume with a .tar's files, the bytes sent under the name, then selects it with a toast (parity V2) | P0 | `volumes_S27_importFromFile`, smoke `volumes-import` |
| volumes-S28 | A bad archive stays in the sheet in plain words; no volume is left | P1 | `volumes_S28_importFailureStaysInTheSheet` |
| volumes-S29 | Info and Files tabs: Files browses /volume on a helper container, removed when the tab, row, machine or page changes (parity V4) | P1 | `volumes_S29_filesTabOnAHelperContainer`, smoke `volumes-import` |
| volumes-S30 | Sort menu: Name, Size, Created; the same field again turns the direction round (parity V5) | P1 | `volumes_S26_sortMenu`, smoke `volumes` |
| volumes-S31 | Between Colima running and Docker answering the page keeps the starting state (T12, EV-01) | P0 | `volumes_S25_dockerGapKeepsTheStartingState`, smoke `volumes-docker-gap` |
| volumes-S32 | Unused volumes under a folded "Unused" header at the end; the choice kept; a search shows the matches (owner's last notes, T2) | P1 | `volumes_S32_unusedFolded`, flow `resources-inactive-fold`, surface `volumes.list` |
| volumes-S33 | Import from a path in the New Volume sheet, progress, and a bad archive in plain words (Rust) | P1 | `volumes_s27_28_import_from_a_file_with_progress_and_a_bad_archive`, flow `resources-volumes` |
| volumes-S34 | No export: the page has none (Rust) | P2 | surface `volumes.selected` |
| volumes-S35 | A host where no volume is in use still lists its volumes: the Unused fold is open (explore test of beta.3, E4) | P1 | `volumes_s35_a_host_with_nothing_in_use_lists_its_rows` |

## Snapshot surfaces (`swift run CastleUIRender --surface volumes.<state> --scenario <name> --appearance both`)

`volumes.list`, `volumes.loading`, `volumes.empty`, `volumes.selected`, `volumes.error`, `volumes.long-names`, `volumes.many`, `volumes.search-none`, `volumes.sheet-new`, `volumes.sheet-invalid`, `volumes.confirm-delete`, `volumes.blocked-in-use`, `volumes.confirm-prune`, `volumes.prune-none`, `volumes.toast`, `volumes.new`, `volumes.engine-off.{stopped,stopped-other,starting,none,no-colima,failed}`.

UI smoke: `Scripts/ui/flows/volumes.yaml` (open the page, select, open the sheet, create, delete, prune).
