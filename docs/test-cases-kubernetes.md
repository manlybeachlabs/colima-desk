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
| kubernetes-S06 | CASE-K8S-06 | Logs stream lines | P0 | `CASE_K8S_06_logsStream` |
| kubernetes-S07 | CASE-K8S-07 | Leaving logs cancels stream | P1 | `CASE_K8S_07_leavingLogsCancels` |
| kubernetes-S08 | CASE-K8S-08 | Delete asks first | P0 | `CASE_K8S_08_deleteAsks` |
| kubernetes-S09 | CASE-K8S-09 | Confirm deletes the pod | P0 | `CASE_K8S_09_deleteConfirmed` |
| kubernetes-S10 | CASE-K8S-10 | Cancel keeps the pod | P1 | `CASE_K8S_10_deleteCancelled` |
| kubernetes-S11 | CASE-K8S-11 | Failed delete toast | P1 | `CASE_K8S_11_deleteFails` |
| kubernetes-S12 | CASE-K8S-12 | Service list columns | P0 | `CASE_K8S_12_servicesListColumns` |
| kubernetes-S13 | CASE-K8S-13 | Open forwards and opens URL | P0 | `CASE_K8S_13_openForwardsAndOpens` |
| kubernetes-S14 | CASE-K8S-14 | Open reuses forward | P1 | `CASE_K8S_14_openReusesForward` |
| kubernetes-S15 | CASE-K8S-15 | No port or failed forward | P2 | `CASE_K8S_15_openFailsOrNoPort` |
| kubernetes-S16 | CASE-K8S-16 | Kubernetes off state | P0 | `CASE_K8S_16_kubernetesOffState` |
| kubernetes-S17 | CASE-K8S-17 | Enable opens edit sheet via Navigator | P0 | `CASE_K8S_17_enableOpensEditSheet` |
| kubernetes-S18 | CASE-K8S-18 | Loading, error, retry | P1 | `CASE_K8S_18_loadingErrorRetry` |
| kubernetes-S19 | CASE-K8S-19 | Empty lists and machine change | P1 | `CASE_K8S_19_emptyAndMachineChange` |
