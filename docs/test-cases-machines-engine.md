# Test cases: machines engine

Test names start with the case id. Golden files: `Tests/DeskEngineTests/Colima/Golden`. Integration against the fakes: `ColimaIntegrationTests`. CLI flow: `Scripts/e2e/flows/machines-engine.yaml`.

Case ids are `CASE-COLIMA-nn` (the lint pattern); `nn` is the number of the spec scenario `machines-engine-Snn`. The `Folders:` line stays out on purpose: `DeskEngineTests` is one folder shared by every engine job, so only the `Colima*` files follow the rule.

| Case | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-COLIMA-01 | machines-engine-S01 | Every machine is listed | P0 | `CASE_COLIMA_01_listParsesEveryMachine` |
| CASE-COLIMA-02 | machines-engine-S02 | No machine yet | P0 | `CASE_COLIMA_02_listEmpty` |
| CASE-COLIMA-03 | machines-engine-S03 | Colima is not installed | P0 | `CASE_COLIMA_03_notInstalled` |
| CASE-COLIMA-04 | machines-engine-S04 | The colima executable is found | P0 | `CASE_COLIMA_04_locatorOrder` |
| CASE-COLIMA-05 | machines-engine-S05 | A running machine's status | P0 | `CASE_COLIMA_05_statusRunning` |
| CASE-COLIMA-06 | machines-engine-S06 | A stopped machine's status | P0 | `CASE_COLIMA_06_statusNotRunning` |
| CASE-COLIMA-07 | machines-engine-S07 | The version | P1 | `CASE_COLIMA_07_version` |
| CASE-COLIMA-08 | machines-engine-S08 | Start shows progress | P0 | `CASE_COLIMA_08_startProgress` |
| CASE-COLIMA-09 | machines-engine-S09 | Stop, and force stop | P0 | `CASE_COLIMA_09_stopForce` |
| CASE-COLIMA-10 | machines-engine-S10 | Restart | P1 | `CASE_COLIMA_10_restart` |
| CASE-COLIMA-11 | machines-engine-S11 | Create passes every field as a flag | P0 | `CASE_COLIMA_11_createFlags` |
| CASE-COLIMA-12 | machines-engine-S12 | Edit restarts with the new flags | P0 | `CASE_COLIMA_12_editStopsThenStarts` |
| CASE-COLIMA-12 | machines-engine-S12 | Edit refuses fields Colima cannot change; an emptied list is cleared | P0 | `CASE_COLIMA_12_editRefusesFieldsColimaCannotChange`, `CASE_COLIMA_12_editClearsEmptiedLists` |
| CASE-COLIMA-13 | machines-engine-S13 | Delete | P0 | `CASE_COLIMA_13_deleteFlags` |
| CASE-COLIMA-14 | machines-engine-S14 | A failing command explains itself | P0 | `CASE_COLIMA_14_failureMessage` |
| CASE-COLIMA-15 | machines-engine-S15 | A command that hangs ends | P1 | `CASE_COLIMA_15_timeout`, `CASE_COLIMA_15_timeoutKillsAChildThatIgnoresTerm`, `CASE_COLIMA_15_cancelKillsAChildThatIgnoresTerm` (the real runner) |
| CASE-COLIMA-16 | machines-engine-S16 | Usage of a running machine | P0 | `CASE_COLIMA_16_usageParse` |
| CASE-COLIMA-17 | machines-engine-S17 | Usage of a stopped machine | P1 | `CASE_COLIMA_17_usageStopped` |
| CASE-COLIMA-18 | machines-engine-S18 | The machine's configuration | P0 | `CASE_COLIMA_18_configRead` |
| CASE-COLIMA-18 | machines-engine-S18 | The configuration is read from Colima's folder; a missing file is refused | P0 | `CASE_COLIMA_18_configFolderFollowsColima` |
| CASE-COLIMA-17 | machines-engine-S17 | Usage of a stopped machine (real ssh text) | P1 | `CASE_COLIMA_17_usageStoppedRealSshText` |
| CASE-COLIMA-16 | machines-engine-S16 | Usage probes the data disk | P0 | `CASE_COLIMA_16_usageProbesTheDataDisk` |
| CASE-COLIMA-19 | machines-engine-S19 | A shell in the machine | P1 | `CASE_COLIMA_19_shellSession` |
| CASE-COLIMA-20 | machines-engine-S20 | Start and restart do not save into the person's colima.yaml (`--save-config=false`) | P0 | `CASE_COLIMA_08_startProgress`, `CASE_COLIMA_10_restart` |
| CASE-COLIMA-21 | machines-engine-S21 | The hint of a failed command names the machine's `--profile`; a failed create's hint names every flag | P0 | `CASE_COLIMA_21_failureHintNamesTheProfile`, `CASE_COLIMA_21_createHintNamesEveryFlag` |
| CASE-COLIMA-22 | machines-engine-S22 | The error line of a failed command is not also a progress line | P1 | `CASE_COLIMA_22_failureLineIsNotProgress` |
| CASE-COLIMA-23 | machines-engine-S23 | A Colima line is read into tidy words, its step (`context=`, download) and a fraction (percentage) | P0 | `CASE_COLIMA_23_progressLineStepAndWords`, `OperationTests.CASE_BKD_10_stepsFollowColimaLines` |
| CASE-COLIMA-24 | machines-engine-S24 | A carriage return ends a line (a redrawing download bar); a bar redraw replaces its line in the operation | P0 | `CASE_COLIMA_24_carriageReturnEndsALine`, `OperationTests.CASE_BKD_10_downloadBarReplacesItsLine` |
| CASE-COLIMA-25 | machines-engine-S25 | Colima's and Lima's lines in plain words (`( 1/5) 🕐 SSH connection` → "Waiting for SSH connection (1 of 5)", no `[hostagent]`, `context=vm` → "the machine"); Lima's boot lines are the machine step, its image lines the download (raw no-terminal transcript) | P1 | `CASE_COLIMA_25_limaLinesInPlainWordsAndTheirSteps` |
| CASE-COLIMA-26 | machines-engine-S26 | The download amount is the newest file growing in Colima's cache (`$HOME/Library/Caches/colima/caches`, read only; `DESK_COLIMA_CACHE_DIR` for the fake); a file that does not grow is not it | P0 | `CASE_COLIMA_26_imageCacheMeasuresTheGrowingFile`, `ColimaCreateTranscriptTests.withNoTerminalTheDownloadPrintsNoBarAndGrowsAFileInThePrivateCache` |
| CASE-COLIMA-27 | machines-engine-S27 | The log files of a profile (Colima's daemon log, Lima's `ha.stderr.log`, the boot console `serial.log`) in COLIMA_HOME and LIMA_HOME, read only, their last lines | P2 | `CASE_COLIMA_27_logFilesOfAProfile` |
| CASE-COLIMA-28 | machines-engine-S26 | The image file that stops growing for 2 s at 90 % of its size or more means Colima unpacks it: "Unpacking the Linux image…" with no bar until the next step | P1 | `CASE_COLIMA_28_aStalledFullDownloadMeansUnpacking`, `OperationTests.CASE_BKD_25_downloadBytesAndTheDoneEdge`, `CreateMachinesTests.CASE_MCH_63_downloadAmountInTheStepsAndTheRow`, flow `machines-create-default-steps` |
| CASE-COLIMA-29 | machines-engine-S25 | A running machine listed without a socket gets the one in its profile folder (no "Not available" right after done) | P1 | `CASE_COLIMA_29_runningMachineSocketFromItsFolder` |
| CASE-COLIMA-35 | machines-engine-S30 | The host agent's pid file of a profile (LIMA_HOME, default `<COLIMA_HOME>/_lima`), its process's CPU time and memory; no file is a plain-words error | P1 | `CASE_COLIMA_35_hostAgentProcessOfAProfile` |
| CASE-COLIMA-36 | machines-engine-S30 | fake-colima writes ha.pid with a live process of the running machine and removes it at stop | P1 | `ColimaHostAgentPidTests.CASE_COLIMA_36_fakeWritesALiveHostAgentPid` |
| CASE-COLIMA-37 | machines-engine-S31 | Colima's k3s lines (`downloading and installing`, `installing`, `loading oci images` with `context=kubernetes`) are the Download Kubernetes step, never the Linux image | P0 | `ColimaAdapterTests.CASE_COLIMA_37_k3sLinesAreTheKubernetesSteps` |
| CASE-COLIMA-38 | machines-engine-S31 | The k3s amount adds up every file that grew in Colima's cache since the start (read only) | P1 | `ColimaAdapterTests.CASE_COLIMA_38_k3sAmountAddsUpTheCacheFiles` |
| CASE-COLIMA-39 | machines-engine-S31 | fake-colima prints Colima's k3s lines the first time Kubernetes is turned on and grows k3s in the private cache; off prints none; on again only starts | P1 | `KubernetesOnFakeTests.CASE_COLIMA_39_fakeColimaPrintsTheK3sLinesOnce` |
