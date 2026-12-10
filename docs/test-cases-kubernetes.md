# Test cases: Kubernetes

Test names start with the case id (`CASE_K8S_<n>_...`; the case id `kubernetes-S<n>` of the spec is the same case). Reducer tests use `TestStore`; every state has a snapshot surface in `Sources/FeatureKubernetes/Surfaces.swift`; the smoke step file is `Scripts/ui/flows/kubernetes.yaml`.

Folders: FeatureKubernetesTests

| Id | Case | Title | Priority | Test name |
|---|---|---|---|---|
| kubernetes-S01 | CASE-K8S-01 | Pods list columns | P0 | `CASE_K8S_01_podsListShowsColumns` |
| kubernetes-S02 | CASE-K8S-02 | Title row counts | P1 | `CASE_K8S_02_titleCounts` |
| kubernetes-S03 | CASE-K8S-03 | Namespace filter narrows pods and services | P0 | `CASE_K8S_03_namespaceFilterNarrows` |
| kubernetes-S04 | CASE-K8S-04 | All namespaces resets filter | P1 | `CASE_K8S_04_allNamespacesResets` |
| kubernetes-S05 | CASE-K8S-05 | Select pod shows details, again clears | P0 | `CASE_K8S_05_selectShowsDetails` |
| kubernetes-S06 | CASE-K8S-06 | Logs stream lines (KubeClient.logsTail, the last 500 lines then follow) | P0 | `CASE_K8S_06_logsStream`, `CASE_K8S_06_logsStreamAsksTheTail` |
| kubernetes-S07 | CASE-K8S-07 | Leaving logs cancels stream | P1 | `CASE_K8S_07_leavingLogsCancels` |
| kubernetes-S08 | CASE-K8S-08 | Delete asks first | P0 | `CASE_K8S_08_deleteAsks` |
| kubernetes-S09 | CASE-K8S-09 | Confirm deletes the pod | P0 | `CASE_K8S_09_deleteConfirmed` |
| kubernetes-S10 | CASE-K8S-10 | Cancel keeps the pod | P1 | `CASE_K8S_10_deleteCancelled` |
| kubernetes-S11 | CASE-K8S-11 | Failed delete toast | P1 | `CASE_K8S_11_deleteFails` |
| kubernetes-S12 | CASE-K8S-12 | Service list columns | P0 | `CASE_K8S_12_servicesListColumns` |
| kubernetes-S13 | CASE-K8S-13 | Open forwards and opens URL | P0 | `CASE_K8S_13_openForwardsAndOpens` |
| kubernetes-S14 | CASE-K8S-14 | Open reuses forward | P1 | `CASE_K8S_14_openReusesForward` |
| kubernetes-S15 | CASE-K8S-15 | No port or failed forward | P2 | `CASE_K8S_15_openFailsOrNoPort` |
| kubernetes-S16 | CASE-K8S-16 | Kubernetes off state (words: it runs inside the machine, turned on per machine) | P0 | `CASE_K8S_16_kubernetesOffState` |
| kubernetes-S17 | CASE-K8S-17 | Machine Settings… (kubernetes-enable) opens edit sheet via Navigator | P0 | `CASE_K8S_17_enableOpensEditSheet` |
| kubernetes-S18 | CASE-K8S-18 | Loading, error, retry | P1 | `CASE_K8S_18_loadingErrorRetry` |
| kubernetes-S19 | CASE-K8S-19 | Empty lists and machine change | P1 | `CASE_K8S_19_emptyAndMachineChange` |
| kubernetes-S20 | CASE-K8S-20 | Page commands work from the menu | P0 | `CASE_K8S_20_menuCommandsAct` |
| kubernetes-S21 | CASE-K8S-21 | Stale load never fills another machine | P0 | `CASE_K8S_21_staleLoadNeverFillsAnotherMachine` |
| kubernetes-S22 | CASE-K8S-22 | Failed logs say so, with Try Again | P1 | `CASE_K8S_22_logsFailureIsShown` |
| kubernetes-S22 | CASE-K8S-23 | A stream that ends empty says so | P1 | `CASE_K8S_23_logsEndedEmptySaysSo` |
| kubernetes-S23 | CASE-K8S-24 | Forwards can be stopped; a forward that ends by itself says why (portForwardFailure) | P1 | `CASE_K8S_24_forwardCanBeStopped`, `CASE_K8S_24_forwardThatEndsSaysWhy` |
| kubernetes-S25 | CASE-K8S-25 | Toast clears when leaving | P2 | `CASE_K8S_25_toastClearsWhenLeaving` |
| kubernetes-S26 | CASE-K8S-26 | Namespace change hides both selections | P2 | `CASE_K8S_26_namespaceChangeHidesBothSelections` |
| kubernetes-S18 | CASE-K8S-27 | Leaving during a load loads again on return | P1 | `CASE_K8S_27_leavingDuringLoadLoadsAgain` |
| kubernetes-S27 | CASE-K8S-28 | Back on the page it reads again: a machine stopped meanwhile is quiet (no error screen), a machine back reads again | P1 | `CASE_K8S_28_backOnTheLoadedPageReadsAgainAndShowsAStoppedMachine` |
| kubernetes-S28 | CASE-K8S-29 | A forward whose kubectl died leaves the list at the next check with kubectl's reason, and Open starts a new forward instead of reusing the dead port | P1 | `CASE_K8S_29_deadForwardIsNotReused`, `CASE_K8S_29_openChecksTheForwardIsAlive` |
| kubernetes-S29 | CASE-K8S-30 | The page notices the machine stopping while on screen (the event stream ends, as on Containers): the pods stay until the engine state says stopped, then the engine-off state | P1 | `CASE_K8S_30_machineStoppingOnScreenShowsStopped`, smoke `kubernetes-stopped-outside` |
| kubernetes-S30 | CASE-K8S-31 | Pod Age counts to the date dependency, refreshed on every load and tick | P1 | `CASE_K8S_31_ageClockFollowsTheDate` |
| kubernetes-S31 | CASE-K8S-32 | A restarted pod's Logs tab has a Previous container toggle | P2 | `CASE_K8S_32_previousLogsAreAsked` |
| kubernetes-S32 | CASE-K8S-33 | Open on 443/8443 uses https | P2 | `CASE_K8S_33_openOnTlsPortUsesHttps` |
| kubernetes-S33 | CASE-K8S-34 | The forward Stop button is reachable by id `kubernetes-stop-forward-<service>-<port>` | P2 | smoke `kubernetes` |
| kubernetes-S24 | smoke | List and detail layout, No Selection, menu steps | P1 | flow `kubernetes` (`Scripts/ui/flows/kubernetes.yaml`) |
| kubernetes-S34 | CASE-K8S-35 | Only after 10 s of refusals while the engine reads running: a machine still stopping shows Stopping…, a stopped one Machine is stopped | P1 | `CASE_K8S_35_stoppingMachineSaysStopping` |
| kubernetes-S35 | CASE-K8S-36 | Open that cannot start a forward (service no longer listed, no machine) shows a toast with the reason and a next step; never silent | P1 | `CASE_K8S_36_openThatCannotStartIsNeverSilent`, smoke `kubernetes` |
| kubernetes-S36 | CASE-K8S-37 | Engine off: Pods and Services show the one engine-off state centred in the page, ask nothing while the machine is off, Start in place, read the cluster when the engine runs; a stopped machine is never an error screen | P0 | `CASE_K8S_37_engineOffStartInPlace` |
| kubernetes-S37 | CASE-K8S-38 | The machines cannot be read (`.unavailable`): Pods and Services show that error with Try Again (it reads the machines again), never nothing | P0 | `CASE_K8S_38_unavailableShowsTheMachinesError`, smoke `kubernetes-error` |
| kubernetes-S37 | CASE-K8S-39 | "Not running" from the page's own read is no answer while the shell says unknown (start on open deciding): nothing shown, never "Machine is stopped" (T12) | P0 | `KubernetesEngineUnavailableTests.CASE_K8S_39_notRunningWhileShellUnknownShowsNothing` |
| kubernetes-S39 | CASE-K8S-40 | Pods Sort & Filter: name, status, age; all or running only | P1 | `KubernetesParityTests.CASE_K8S_40_sortAndFilterPods`, surfaces `kubernetes.sort-*`, `kubernetes.filter-running-empty`, smoke `kubernetes-pod-tabs` (the menu is there) |
| kubernetes-S40 | CASE-K8S-41 | Pod Terminal tab opens kubectl exec; menu Open Pod Terminal | P0 | `KubernetesParityTests.CASE_K8S_41_terminalTabOpensAShellInThePod`, `KubeAdapterTests.S27_execOpensAShellInThePod`, surfaces `kubernetes.pod-terminal*`, smoke `kubernetes-pod-tabs` |
| kubernetes-S41 | CASE-K8S-42 | Pod Stats tab: figures, or a calm line without metrics-server; read again every few ticks | P1 | `KubernetesParityTests.CASE_K8S_42_statsTabShowsFiguresOrSaysWhyNot`, `KubeAdapterTests.S26_*`, surfaces `kubernetes.pod-stats*`, smoke `kubernetes-pod-tabs` |
| kubernetes-S38 | CASE-K8S-43 | Turn On Kubernetes asks, edits the machine in place, shows progress until the cluster answers | P0 | `KubernetesParityTests.CASE_K8S_43_turnOnAsksThenEditsTheMachineInPlace`, surfaces `kubernetes.turn-on-*`, smoke `kubernetes-turn-on` |
| kubernetes-S38 | CASE-K8S-44 | A failed Turn On says why, with Try Again | P1 | `KubernetesParityTests.CASE_K8S_44_turnOnFailureSaysWhyWithTryAgain`, surface `kubernetes.turn-on-failed` |
| kubernetes-S44 | CASE-K8S-45 | A service without a selector (kubernetes), ExternalName or only UDP has no active Open: dimmed with a help tag, the detail says why in one line, a press never forwards | P0 | `KubernetesTests.CASE_K8S_45_serviceWithoutSelectorHasNoOpen`, surface `kubernetes.service-no-selector` |
| kubernetes-S44 | CASE-K8S-46 | A failed port-forward reads plain words in the toast; kubectl's text only under Details in the detail; a new Open clears it | P0 | `KubernetesTests.CASE_K8S_46_forwardFailureInPlainWordsWithDetails`, `KubernetesTests.CASE_K8S_15_openFailsOrNoPort` |
| kubernetes-S42 | CASE-K8S-47 | Turn Off (toolbar) asks the off notice; Cancel changes nothing; Turn Off edits with Kubernetes off; the page says it is off with Turn On | P0 | `KubernetesTests.CASE_K8S_47_turnOffAsksThenShowsOffWithTurnOn`, flow `kubernetes-turn-off` |
| kubernetes-S42 | CASE-K8S-48 | One notice, the same words on every surface: restart, containers stop about a minute, first time Colima downloads k3s (about 240 MB) | P0 | `KubernetesTests.CASE_K8S_48_oneNoticeBeforeKubernetesTurnsOnOrOff`, surfaces `kubernetes.turn-on-ask`, `machines.kubernetes-notice` |
| kubernetes-S44 | CASE-K8S-49 | fake-kubectl refuses to forward a service without a selector with kubectl's own words | P1 | `KubernetesOnFakeTests.CASE_K8S_49_fakeKubectlRefusesAServiceWithoutSelector` |
| kubernetes-S44 | CASE-K8S-50 | Stop forwarding, delete a pod and turn Kubernetes off fail in plain words in the toast (already gone, did not answer, refused, try again), never kubectl's or Colima's message alone (ev-or1) | P1 | `KubernetesFeatureTests.CASE_K8S_50_otherFailuresInPlainWords`, `KubernetesFeatureTests.CASE_K8S_11_deleteFails` |
| kubernetes-S45 | CASE-K8S-51 | Finished pods under a folded "Finished" header at the end of Pods; the choice kept (owner's last notes, T2) | P1 | `KubernetesTests.CASE_K8S_51_finishedPodsFolded`, flow `pods-inactive-fold`, surface `kubernetes.pods` |
| kubernetes-S46 | CASE-K8S-52 | A cluster from a kubeconfig file lists and acts like a Colima cluster, with the context name; no Turn Off, no Machine Settings; the delete question names the cluster | P0 | `case_k8s_52_a_kubeconfig_cluster_lists_and_names_the_cluster` (reducer), flow `kube-remote` |
| kubernetes-S47 | CASE-K8S-53 | An expired token reads "The login for <cluster> has expired" with the way to sign in again and Try Again | P0 | `case_k8s_53_an_expired_token_says_how_to_sign_in_again` (reducer), state `expired-token` |
| kubernetes-S48 | CASE-K8S-54 | No kubectl says kubectl is not installed, with Try Again | P1 | `case_k8s_54_no_kubectl_says_what_to_install`, state `no-kubectl` |
| kubernetes-S49 | CASE-K8S-55 | An unreachable cluster names the cluster, says what to check and keeps the reason under Details | P1 | `case_k8s_55_an_unreachable_cluster_names_the_cluster`, state `unreachable` |
| kubernetes-S50 | CASE-K8S-56 | The namespace filter is kept per cluster; a namespace that is gone falls back to All namespaces | P1 | `case_k8s_56_the_namespace_is_kept_per_cluster` |
| kubernetes-S51 | CASE-K8S-57 | A Docker host or no target has no cluster: one plain line, nothing to press | P2 | `case_k8s_57_a_docker_host_has_no_cluster`, state `no-cluster` |
| kubernetes-S01..S45 | CASE-K8S-58 | The Rust reducer ports of the Swift cases above, named `kubernetes_s<nn>_...` in `desk_state::kube` (TcaStore; the delete, Turn On and load flows are exhaustive) | P0 | `kubernetes_s03_...`, `kubernetes_s08_...` and the others of the file |
