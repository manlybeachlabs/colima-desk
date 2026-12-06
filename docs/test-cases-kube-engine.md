# Test cases: Kubernetes engine

Folders: Tests/DeskEngineTests/Kube*, Tests/DeskCLITests/KubeCommand*

Test names start with the case id. Unit tests run on golden kubectl output (`Tests/DeskEngineTests/KubeGolden`).

| Id | Title | Priority | Test name |
|---|---|---|---|
| kube-engine-S01 | Pods of all namespaces | P0 | `KubeAdapterTests.S01_podsAllNamespaces` |
| kube-engine-S02 | Pods of one namespace | P0 | `KubeAdapterTests.S02_podsOneNamespace` |
| kube-engine-S03 | Failing and terminating pods | P0 | `KubeAdapterTests.S03_podStates` |
| kube-engine-S04 | Services | P0 | `KubeAdapterTests.S04_services` |
| kube-engine-S05 | Namespaces | P0 | `KubeAdapterTests.S05_namespaces` |
| kube-engine-S06 | Pod logs follow | P0 | `KubeAdapterTests.S06_logsFollow` |
| kube-engine-S07 | Delete a pod | P0 | `KubeAdapterTests.S07_deletePod` |
| kube-engine-S08 | Delete a service | P1 | `KubeAdapterTests.S08_deleteService` |
| kube-engine-S09 | Context and KUBECONFIG | P0 | `KubeAdapterTests.S09_contextAndKubeconfig` |
| kube-engine-S10 | Context to machine | P1 | `KubeAdapterTests.S10_contextToMachine` |
| kube-engine-S11 | Port forward URL | P0 | `KubeAdapterTests.S11_portForwardUrl` |
| kube-engine-S12 | Free local port | P1 | `KubeAdapterTests.S12_freePort` |
| kube-engine-S13 | Stop a forward | P0 | `KubeAdapterTests.S13_stopForward` |
| kube-engine-S14 | Fallback through colima ssh | P0 | `KubeAdapterTests.S14_sshFallback` |
| kube-engine-S15 | Forward needs kubectl | P1 | `KubeAdapterTests.S15_forwardNeedsKubectl` |
| kube-engine-S16 | Neither kubectl nor colima | P1 | `KubeAdapterTests.S16_nothingInstalled` |
| kube-engine-S17 | Context missing | P1 | `KubeAdapterTests.S17_contextMissing` |
| kube-engine-S18 | Cluster does not answer | P1 | `KubeAdapterTests.S18_unreachable` |
| kube-engine-S19 | CLI flow | P0 | `KubeCommandTests.S19_cliParsesAndPrints` |
| kube-engine-S20 | A forward that dies | P0 | `KubeAdapterTests.S20_forwardThatDies`, `KubeForwardTests.kube_engine_S20_forwardThatDiesLeavesTheList`, `KubeCommandTests.S20_forwardCommandFailsWhenTheForwardDies` |
| kube-engine-S21 | Quitting stops every forward | P0 | `KubeAdapterTests.S21_stopAllForwards`, `KubeForwardTests.kube_engine_S21_stopAllForwards` |
| kube-engine-S22 | Calls have a deadline | P1 | `KubeAdapterTests.S22_callDeadline`, `KubeAdapterTests.S22_readsCarryARequestTimeout` |
| kube-engine-S23 | A dev or test run never reaches a real kubectl | P0 | `KubeAdapterTests.S23_pinnedRunNeverFindsHomebrewKubectl`, e2e `kube-engine-no-kubectl` |
| kube-engine-S24 | A running kubectl `wait()` returns after another process runner's timeout task is cancelled | P1 | `KubeRunnerWaitTests.S24_*` |
| kube-engine-S25 | A forward that starts during a read stays listed | P0 | `KubeForwardTests.kube_engine_S25_forwardStartedDuringAReadStaysListed`, smoke `kubernetes` (forwards still listed after the tick) |
| kube-engine-S26 | `kubectl top pod`: figures, no metrics API, no sample yet | P1 | `KubeAdapterTests.S26_topReadsCpuAndMemory`, `KubeAdapterTests.S26_topWithoutMetricsServerIsCalm` |
| kube-engine-S27 | `kubectl exec -it` opens a shell in the pod (bash, else sh) | P1 | `KubeAdapterTests.S27_execOpensAShellInThePod` |
