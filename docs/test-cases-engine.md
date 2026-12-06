# Test cases: the engine of a new machine

Test names start with the case id. Spec: [spec-engine.md](spec-engine.md). Reducer tests use `TestStore`; surfaces are in `Sources/FeatureMachines/Surfaces.swift` and `Sheet/MachineSheetSurfaces.swift`; flows in `Scripts/ui/flows/engine-*.yaml` run on the fakes (`FAKE_KRUNKIT=missing`, `FAKE_HOST_MACOS=13`).

| Id (spec scenario engine-Snn) | Title | Priority | Test name |
|---|---|---|---|
| CASE-ENG-01 | S01: every piece there is eligible, Krunkit's version read | P0 | `ColimaEngineCapabilityTests.CASE_ENG_01_eligibleMacReadsKrunkitAndItsVersion` |
| CASE-ENG-02 | S01: the first missing piece in plain words, in order | P0 | `ColimaEngineCapabilityTests.CASE_ENG_02_firstMissingPieceInPlainWords` |
| CASE-ENG-03 | S01: limactl info, versions, Colima's minimum | P1 | `ColimaEngineCapabilityTests.CASE_ENG_03_parsers` |
| CASE-ENG-04 | S01: host knobs only on a private run | P1 | `ColimaEngineCapabilityTests.CASE_ENG_04_hostKnobsOnlyOnAPrivateRun` |
| CASE-ENG-05 | S02: krunkit start flags drop `--vz-rosetta` | P0 | `ColimaEngineCapabilityTests.CASE_ENG_05_krunkitStartFlagsDropRosetta` |
| CASE-ENG-06 | S01, S04: over the fake tools (limactl, krunkit, brew), install, krunkit create | P0 | `ColimaEngineCapabilityTests.CASE_ENG_06_overTheFakeTools` |
| CASE-ENG-10 | S02: eligible Create Default Machine makes Krunkit, caption and line | P0 | `EngineChoiceTests.CASE_ENG_10_eligibleCreateMakesKrunkit`, surface `machines.empty-krunkit`, flow `engine-default-krunkit` |
| CASE-ENG-11 | S03: Use Apple Virtualization instead | P0 | `EngineChoiceTests.CASE_ENG_11_useAppleVirtualizationInstead`, surface `machines.empty-vz-chosen`, flow `engine-use-vz` |
| CASE-ENG-12 | S04: Install Krunkit only when pressed, then Krunkit; between brew's end and the new read it says "Checking Krunkit…" with the steps, never "Krunkit isn't installed." again (EV3-02) | P0 | `EngineChoiceTests.CASE_ENG_12_installKrunkitOnlyWhenPressed`, surfaces `machines.empty-krunkit-missing`, `machines.empty-krunkit-installing`, flow `engine-install-krunkit` |
| CASE-ENG-13 | S04: no Homebrew shows the command; a failed install | P1 | `EngineChoiceTests.CASE_ENG_13_noHomebrewShowsTheCommand`, surface `machines.empty-no-brew` |
| CASE-ENG-14 | S05: not eligible uses Apple Virtualization with the reason | P0 | `EngineChoiceTests.CASE_ENG_14_notEligibleUsesAppleVirtualizationWithTheReason`, surface `machines.empty-not-eligible`, flow `engine-not-eligible` |
| CASE-ENG-15 | S06: Customize… keeps the page's engine | P1 | `EngineChoiceTests.CASE_ENG_15_customizeKeepsThePageEngine` |
| CASE-ENG-16 | S08: badge, row value and Info row | P0 | `EngineChoiceTests.CASE_ENG_16_engineShowsInTheRowAndInfo`, surface `machines.list`, flow `engine-default-krunkit` |
| CASE-ENG-20 | S06: the sheet starts on Krunkit; Rosetta only under Compatibility | P0 | `SheetEngineTests.CASE_ENG_20_newMachineStartsOnKrunkit`, surfaces `machines-sheet.new-engine-krunkit`, `machines-sheet.new-engine-vz`, flow `engine-sheet` |
| CASE-ENG-21 | S06: the sheet offers Install Krunkit | P0 | `SheetEngineTests.CASE_ENG_21_sheetOffersInstallKrunkit`, surfaces `machines-sheet.new-engine-krunkit-missing`, `machines-sheet.new-engine-installing` |
| CASE-ENG-22 | S06: not eligible sheet | P1 | `SheetEngineTests.CASE_ENG_22_notEligibleSheet`, surface `machines-sheet.new-engine-not-eligible` |
| CASE-ENG-23 | S07: edit keeps the engine, read-only | P0 | `SheetEngineTests.CASE_ENG_23_editKeepsTheEngine`, surface `machines-sheet.edit-engine`, flow `engine-sheet` |
| CASE-ENG-30 | S09: first run creates on the engine it shows | P1 | `FirstRunEngineTests.CASE_ENG_30_firstRunCreatesOnTheEngineItShows` |
| CASE-ENG-31 | S09: first run waits for Krunkit | P1 | `FirstRunEngineTests.CASE_ENG_31_firstRunWaitsForKrunkit` |
| CASE-ENG-32 | S10: the tools check (Colima, docker, Krunkit, brew) and `brew install <formula>` one per call over the fakes | P0 | `ToolCheckTests.CASE_ENG_32_toolCheckAndInstallOverTheFakes` |
