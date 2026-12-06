# Test cases: design forms

Test names start with the case id. Reducer-free: these are views and value models, tested as values plus snapshots.

| Id | Title | Priority | Test name |
|---|---|---|---|
| design-forms-S01 | Field binds text | P0 | `FormsTests.S01_fieldKeepsText` |
| design-forms-S02 | Validation message words and tone | P0 | `FormsTests.S02_validationMessage` |
| design-forms-S03 | Stepper steps and clamps | P0 | `FormsTests.S03_stepperClamps` |
| design-forms-S04 | Slider snaps to steps and range | P0 | `FormsTests.S04_sliderSnaps` |
| design-forms-S05 | Toggle flips | P0 | `FormsTests.S05_toggleFlips` |
| design-forms-S06 | Segmented choice selects | P1 | `FormsTests.S06_choiceSelects` |
| design-forms-S07 | Path shortens in the middle | P1 | `FormsTests.S07_pathShortening` |
| design-forms-S08 | Disabled rows have ids and ignore state | P2 | `FormsTests.S08_idsPresent` |
| design-forms-S09 | Confirm runs once, cancel does not | P0 | `FormsTests.S09_confirmRunsOnce` |
| design-forms-S10 | Destructive confirm style | P1 | `FormsTests.S10_destructiveStyle` |
| design-forms-S11 | Checkbox reported | P0 | `FormsTests.S11_checkboxReported` |
| design-forms-S12 | Escape cancels | P1 | `FormsTests.S12_escapeCancels` |
| design-forms-S13 | Error screen words | P1 | `FormsTests.S13_errorScreen` |
| design-forms-S14 | Not installed command | P1 | `FormsTests.S14_notInstalled` |
| design-forms-S15 | Long text snapshots | P2 | `FormsTests.S15_longTextRenders` |
| design-forms-S16 | About version line | P0 | `FormsTests.S16_aboutVersion` |
| design-forms-S17 | About actions | P1 | `FormsTests.S17_aboutActions` |
| design-forms-S18 | Licences rows | P1 | `FormsTests.S18_licencesRows` |
| design-forms-S19 | Licence text toggles | P1 | `FormsTests.S19_licenceTextToggles` |
| design-forms-S20 | A segmented choice names each side by id when asked (machine-ux A2, M55) | P2 | `FormsTests.S20_segmentIDs` |
