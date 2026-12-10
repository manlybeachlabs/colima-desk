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
| machines-sheet-S34 | Create turns into the steps at once; the page runs it; the end closes the sheet | P0 | `MachineSheetTests.S34_create`, `CreateMachinesTests.CASE_MCH_32_createOutlivesTheSheet`, flow `machines-create-progress` |
| machines-sheet-S35 | Save calls the client | P0 | `MachineSheetTests.S35_save` |
| machines-sheet-S36 | A failed create names the step, says what to do, Try Again (deletes a partly made machine after asking) | P0 | `MachineSheetTests.S36_createFails`, `CreateMachinesTests.CASE_MCH_35_failureAndTryAgain`, flow `machines-create-fails` |
| machines-sheet-S37 | Cancel | P1 | `MachineSheetTests.S37_cancel` |
| machines-sheet-S38 | Host unreadable and retry | P1 | `MachineSheetTests.S38_hostFails` |
| machines-sheet-S39 | Small host defaults | P2 | `MachineSheetTests.S39_smallHost` |
| machines-sheet-S41 | Colima-reserved names refused, short-name uniqueness | P0 | `MachineSheetTests.S41_colimaNamesReserved` |
| machines-sheet-S42 | Mount type menu by VM type, fixed on edit | P1 | `MachineSheetTests.S42_mountTypeRules` |
| machines-sheet-S43 | Editing a running machine: Save and Restart | P1 | `MachineSheetTests.S43_runningMachineSaveAndRestart` |
| machines-sheet-S40 | Cancel while creating asks; Stop and Delete goes to the page; Hide closes and the create goes on | P0 | `MachineSheetTests.S40_cancelWhileCreatingAsks`, `CreateMachinesTests.CASE_MCH_34_stopCreatingCancelsThenDeletes`, flow `machines-create-progress` |
| machines-sheet-S44 | Editing a stopped machine says that saving starts it (Save and Start) | P0 | `MachineSheetTests.S44_stoppedMachineSaveStartsIt` |
| machines-sheet-S45 | The free space of the Mac does not cap the disk; a hint warns | P1 | `MachineSheetTests.S45_diskIsNotCappedByFreeSpace` |
| machines-sheet-S46 | Linux offers QEMU only, no Rosetta | P1 | `machines_sheet_s46_linux_offers_qemu_only` |
