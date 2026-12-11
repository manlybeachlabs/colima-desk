# Test cases: machines sheet

Folders: Sources/FeatureMachines/Sheet, Tests/FeatureMachinesTests/Sheet*

Test names start with the case id.

| Id | Title | Priority | Test name |
|---|---|---|---|
| machines-sheet-S20 | Safe defaults; the first machine activates and says 1 to 5 minutes | P0 | `MachineSheetTests.S20_newDefaults`, `MachineSheetTests.S20_firstMachineActivates` |
| machines-sheet-S21 | Name rules | P0 | `MachineSheetTests.S21_nameRules` |
| machines-sheet-S22 | Name is unique | P0 | `MachineSheetTests.S22_nameUnique` |
| machines-sheet-S23 | CPUs and memory bounded by host | P0 | `MachineSheetTests.S23_hostBounds` |
| machines-sheet-S24 | Disk only grows on edit | P0 | `MachineSheetTests.S24_diskGrowOnly` |
| machines-sheet-S25 | Runtime, VM type, arch choices | P1 | `MachineSheetTests.S25_choices` |
| machines-sheet-S26 | Rosetta gating | P0 | `MachineSheetTests.S26_rosetta` |
| machines-sheet-S27 | Kubernetes version | P1 | `MachineSheetTests.S27_kubernetes` |
| machines-sheet-S28 | Mounts add, toggle, remove | P0 | `MachineSheetTests.S28_mounts` |
| machines-sheet-S29 | Mount type follows VM type | P1 | `MachineSheetTests.S29_mountType` |
| machines-sheet-S30 | Activate context opt in | P1 | `MachineSheetTests.S30_activate` |
| machines-sheet-S31 | Read-only fields on edit | P0 | `MachineSheetTests.S31_editReadOnly` |
| machines-sheet-S32 | Summary of a new machine | P0 | `MachineSheetTests.S32_summaryCreate` |
| machines-sheet-S33 | Summary of an edit | P0 | `MachineSheetTests.S33_summaryEdit` |
| machines-sheet-S34 | Create closes the sheet at once; the page runs it as a job in the list; the end says "<name> is ready" (owner round 2) | P0 | `machines_sheet_s34_create_tells_the_page_at_once_and_the_sheet_has_no_progress`, `machines_s110_a_create_through_the_sheet_closes_it_at_once_runs_in_the_list_and_ends_in_a_toast`, flow `machines-background` |
| machines-sheet-S35 | Save closes the sheet; the edit runs as a job and ends in a toast | P0 | `machines_sheet_s35_save_tells_the_page_to_apply_the_edit`, `machines_s116_saving_an_edit_closes_the_sheet_at_once_and_the_job_ends_in_a_toast` |
| machines-sheet-S36 | A failed create or edit is a failed row with the reason, Retry (asks to delete a leftover) and Edit… (typed values) | P0 | `machines_sheet_s36_a_name_in_use_stays_in_the_sheet_and_nothing_starts`, `machines_s111_a_failed_create_with_a_leftover_is_a_row_with_retry_that_deletes_it_first`, `machines_s112_retry_without_a_leftover_creates_again_without_deleting`, `machines_s117_a_failed_edit_is_a_row_with_the_reason_retry_and_edit`, `machines_s151_edit_on_a_failed_create_reopens_the_sheet_with_what_was_typed_and_dismiss_takes_the_row_away` |
| machines-sheet-S37 | Cancel | P1 | `MachineSheetTests.S37_cancel` |
| machines-sheet-S38 | Host unreadable and retry | P1 | `MachineSheetTests.S38_hostFails` |
| machines-sheet-S39 | Small host defaults | P2 | `MachineSheetTests.S39_smallHost` |
| machines-sheet-S41 | Colima-reserved names refused, short-name uniqueness | P0 | `MachineSheetTests.S41_colimaNamesReserved` |
| machines-sheet-S42 | Mount type menu by VM type, fixed on edit | P1 | `MachineSheetTests.S42_mountTypeRules` |
| machines-sheet-S43 | Editing a running machine: Save and Restart | P1 | `MachineSheetTests.S43_runningMachineSaveAndRestart` |
| machines-sheet-S40 | Cancel… on a running create (page question) asks; Stop and Delete cancels and deletes the partly made machine; the sheet has no Hide | P0 | `machines_sheet_s40_cancel_closes_the_form_and_there_is_nothing_to_stop`, `machines_s115_cancel_on_the_creating_machine_asks_first_then_stops_and_deletes_it` |
| machines-sheet-S44 | Editing a stopped machine says that saving starts it (Save and Start) | P0 | `MachineSheetTests.S44_stoppedMachineSaveStartsIt` |
| machines-sheet-S45 | The free space of the Mac does not cap the disk; a hint warns | P1 | `MachineSheetTests.S45_diskIsNotCappedByFreeSpace` |
| machines-sheet-S46 | Linux offers QEMU only, no Rosetta | P1 | `machines_sheet_s46_linux_offers_qemu_only` |
