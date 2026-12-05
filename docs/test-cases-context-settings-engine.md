# Test cases: context, settings and system engine

Test names start with the case id (`context_settings_engine_S01_...`). Golden files: `Tests/DeskEngineTests/SystemGolden/`.

| Id | Title | Priority | Test name |
|---|---|---|---|
| context-settings-engine-S01 | Docker contexts listed, current marked | P0 | `SystemContextTests.context_settings_engine_S01_listsDockerContexts` |
| context-settings-engine-S02 | Default is current without config | P0 | `SystemContextTests.context_settings_engine_S02_defaultCurrent` |
| context-settings-engine-S03 | Use writes and keeps config | P0 | `SystemContextTests.context_settings_engine_S03_useKeepsConfig` |
| context-settings-engine-S04 | Unknown Docker context refused | P0 | `SystemContextTests.context_settings_engine_S04_unknownRefused` |
| context-settings-engine-S05 | Default removes the setting | P1 | `SystemContextTests.context_settings_engine_S05_defaultRemoves` |
| context-settings-engine-S06 | Broken entry skipped | P1 | `SystemContextTests.context_settings_engine_S06_brokenSkipped` |
| context-settings-engine-S07 | Kube contexts listed | P0 | `SystemKubeTests.context_settings_engine_S07_listsKubeContexts` |
| context-settings-engine-S08 | Kube use rewrites one line | P0 | `SystemKubeTests.context_settings_engine_S08_useRewritesOneLine` |
| context-settings-engine-S09 | Unknown kube context refused | P0 | `SystemKubeTests.context_settings_engine_S09_unknownRefused` |
| context-settings-engine-S10 | Several files | P1 | `SystemKubeTests.context_settings_engine_S10_severalFiles` |
| context-settings-engine-S11 | No kubeconfig | P1 | `SystemKubeTests.context_settings_engine_S11_noFile` |
| context-settings-engine-S12 | Default settings | P0 | `SystemSettingsTests.context_settings_engine_S12_defaults` |
| context-settings-engine-S13 | Settings round trip, separate suites | P0 | `SystemSettingsTests.context_settings_engine_S13_roundTrip` |
| context-settings-engine-S14 | Launch at login state | P0 | `SystemSettingsTests.context_settings_engine_S14_loginState` |
| context-settings-engine-S15 | Launch at login switch | P0 | `SystemSettingsTests.context_settings_engine_S15_loginSwitch` |
| context-settings-engine-S16 | Host resources | P1 | `SystemSettingsTests.context_settings_engine_S16_hostResources` |
| context-settings-engine-S17 | Colima path order | P0 | `SystemSettingsTests.context_settings_engine_S17_colimaPathOrder` |
| context-settings-engine-S18 | cdesk context show (names: `SystemSettingsTests.context_settings_engine_S18_machineContextNames`; the output in the CLI flow) | P0 | `SystemSettingsTests.context_settings_engine_S18_machineContextNames` |
| context-settings-engine-S19 | cdesk context use (CLI flow step) | P0 | `ContextCommandTests.context_settings_engine_S19_useChecksMachine`, `context-settings-engine.yaml` |
| context-settings-engine-S20 | DOCKER_CONTEXT and DOCKER_HOST override the config (found on the real tools, M4r) | P1 | `SystemContextTests.context_settings_engine_S20_environmentOverridesTheConfig` |

The CLI flow `Scripts/e2e/flows/context-settings-engine.yaml` walks S18 and S19 through `cdesk --json`.

Private runs (m3-rev-4-01): a run that is not the person's real use keeps its settings in a private suite (`DESK_SETTINGS_SUITE`, else derived from its private home) and records login item calls in a file of its home instead of calling SMAppService; the real `cx.castle.colima-desk` domain is never touched.

| Case | Behaviour | Guard |
|---|---|---|
| CASE-SYSTEM-01 | which runs are private | `PrivateRunTests.CASE_SYSTEM_01_privateRunsAreRecognised` |
| CASE-SYSTEM-02 | private runs get a test suite and the recording login item | `CASE_SYSTEM_02_…` |
| CASE-SYSTEM-03 | saving settings (launch at login, first run) leaves the real domain unchanged and records the login item call; a regression's change to the real domain is put back | `CASE_SYSTEM_03_…` |
| CASE-SYSTEM-04 | a test settings suite is a plist path inside its private /tmp/dk- folder: saving through it never writes ~/Library/Preferences | `CASE_SYSTEM_04_…` |
