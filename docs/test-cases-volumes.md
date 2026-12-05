# Test cases: Volumes page

Test names start with the case id without its dash (`volumesS01_...`). Reducer tests use `TestStore`; the snapshot surfaces are listed at the end.

| Id | Title | Priority | Test name |
|---|---|---|---|
| volumes-S01 | Loading then list | P0 | `VolumesFeatureTests.volumesS01_loadsList` |
| volumes-S02 | Row content and sort | P0 | `VolumesFeatureTests.volumesS02_rowsSortedWithUsage` |
| volumes-S03 | Search filter and no match | P1 | `VolumesFeatureTests.volumesS03_searchFilters` |
| volumes-S04 | Empty machine | P0 | `VolumesFeatureTests.volumesS04_emptyState` |
| volumes-S05 | Error and Try Again | P0 | `VolumesFeatureTests.volumesS05_errorAndRetry` |
| volumes-S06 | Select shows details | P0 | `VolumesFeatureTests.volumesS06_selectShowsDetails` |
| volumes-S07 | Close panel clears selection | P1 | `VolumesFeatureTests.volumesS07_closeClearsSelection` |
| volumes-S08 | New Volume sheet opens | P0 | `VolumesFeatureTests.volumesS08_sheetOpens` |
| volumes-S09 | Name validation | P0 | `VolumesFeatureTests.volumesS09_nameValidation` |
| volumes-S10 | Create adds and selects | P0 | `VolumesFeatureTests.volumesS10_createAddsAndSelects` |
| volumes-S11 | Create failure keeps sheet | P1 | `VolumesFeatureTests.volumesS11_createFailureKeepsSheet` |
| volumes-S12 | Delete unused with confirm | P0 | `VolumesFeatureTests.volumesS12_deleteUnused` |
| volumes-S13 | Cancel delete | P1 | `VolumesFeatureTests.volumesS13_cancelDelete` |
| volumes-S14 | Delete in use blocked | P0 | `VolumesFeatureTests.volumesS14_deleteInUseBlocked` |
| volumes-S15 | Prune frees space | P0 | `VolumesFeatureTests.volumesS15_pruneFreesSpace` |
| volumes-S16 | Nothing to prune | P1 | `VolumesFeatureTests.volumesS16_nothingToPrune` |
| volumes-S17 | Copy mountpoint | P1 | `VolumesFeatureTests.volumesS17_copyMountpoint` |
| volumes-S18 | Show container navigates | P1 | `VolumesFeatureTests.volumesS18_showContainer` |
| volumes-S19 | Machine switch reloads | P1 | `VolumesFeatureTests.volumesS19_machineSwitchReloads` |

## Extra reducer checks (no scenario of their own)

| Id | Title | Priority | Test name |
|---|---|---|---|
| volumes-S02 | Size and count words | P2 | `VolumesFeatureTests.volumesS02_sizeWords` |
| volumes-S12 | Delete failure toasts the reason | P1 | `VolumesFeatureTests.volumesS12_deleteFailureShowsReason` |
| volumes-S15 | Prune failure toasts the reason | P1 | `VolumesFeatureTests.volumesS15_pruneFailureShowsReason` |
| volumes-S10 | Toast clears itself | P2 | `VolumesFeatureTests.volumesS10_toastClears` |

## Snapshot surfaces (`swift run CastleUIRender --surface volumes.<state> --scenario <name> --appearance both`)

`volumes.list`, `volumes.loading`, `volumes.empty`, `volumes.selected`, `volumes.error`, `volumes.long-names`, `volumes.many`, `volumes.search-none`, `volumes.sheet-new`, `volumes.sheet-invalid`, `volumes.confirm-delete`, `volumes.blocked-in-use`, `volumes.confirm-prune`, `volumes.prune-none`, `volumes.toast`.

UI smoke: `Scripts/ui/flows/volumes.yaml` (open the page, select, open the sheet, create, delete, prune).
