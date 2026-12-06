# Spec: Kubernetes engine (ENG-T5)

`KubePort` over `kubectl` on the machine's context, and `cdesk kube`. Ids `kube-engine-S01` to `S19`.

```gherkin
Feature: Kubernetes of a machine

  Scenario: kube-engine-S01 Pods of all namespaces
    Given a machine with Kubernetes on
    When the person lists pods
    Then every pod shows namespace, name, state, ready containers, restarts, age, node and address

  Scenario: kube-engine-S02 Pods of one namespace
    When the person lists pods of the namespace "default"
    Then only pods of "default" are asked for and shown

  Scenario: kube-engine-S03 A pod that keeps failing shows why
    Given a pod whose container waits with "CrashLoopBackOff"
    Then its state reads "CrashLoopBackOff", and a pod being deleted reads "Terminating"

  Scenario: kube-engine-S04 Services
    When the person lists services
    Then every service shows type, cluster address, external address and ports with their node ports

  Scenario: kube-engine-S05 Namespaces
    When the person lists namespaces
    Then the names come back in order

  Scenario: kube-engine-S06 Pod logs follow
    When the person opens the logs of a pod
    Then lines arrive with their time and keep arriving until the person stops
    And only the latest lines replay (kubectl --tail, 200 in the app, --limit in cdesk), the previous container's log can be read (--previous), and kubectl's own notices are not log lines
    And stopping the reader stops kubectl, even when it has not started yet

  Scenario: kube-engine-S07 Delete a pod
    When the person deletes the pod "web-1" of "default"
    Then kubectl is asked to delete exactly that pod

  Scenario: kube-engine-S08 Delete a service
    When the person deletes the service "web" of "default"
    Then kubectl is asked to delete exactly that service

  Scenario: kube-engine-S09 The machine's context and KUBECONFIG are used
    Given the context "colima-work" and a KUBECONFIG path
    Then every call names that context and runs with that KUBECONFIG

  Scenario: kube-engine-S10 Context names map to machines
    Then "colima" is the machine "default" and "colima-work" is the machine "work"

  Scenario: kube-engine-S11 Port forward gives the local address
    When the person forwards port 80 of the service "web"
    Then the forward is running and shows http://localhost:<port>

  Scenario: kube-engine-S12 A free local port is chosen when none is asked for
    When no local port is given
    Then a free port is picked and the forward uses it

  Scenario: kube-engine-S13 Stopping a forward ends it
    When the person stops the forward
    Then kubectl port-forward ends and the forward is gone from the list

  Scenario: kube-engine-S14 Without kubectl the machine's own kubectl is used
    Given kubectl is not installed on the Mac
    Then lists, logs and delete run through colima ssh with sudo k3s kubectl, on the machine's profile

  Scenario: kube-engine-S15 Port forward needs kubectl on the Mac
    Given kubectl is not installed on the Mac
    When the person forwards a port
    Then the message says to install kubectl

  Scenario: kube-engine-S16 Neither kubectl nor colima
    Then the message says kubectl is missing and how to install it

  Scenario: kube-engine-S17 Context missing means Kubernetes is off
    Given kubectl says the context does not exist
    Then the message says Kubernetes is off on the machine and how to turn it on

  Scenario: kube-engine-S18 A cluster that does not answer
    Given kubectl cannot connect
    Then the message carries what kubectl said

  Scenario: kube-engine-S19 The command line walks the whole flow
    When the person runs cdesk kube pods, services, logs, forward and delete
    Then each prints a table, or JSON with --json
```

  Scenario: kube-engine-S20 A forward that dies
    Given a port forward is running
    When its kubectl exits (pod restarted, cluster stopped, killed)
    Then the forward leaves the list of forwards and its last words are kept for the person
    And cdesk kube forward exits 1 with those words; on SIGINT or SIGTERM it stops kubectl and exits 0
    And the CLI forward lives as long as its command (list and stop of forwards belong to the app); a pod is forwarded as pod/NAME

  Scenario: kube-engine-S21 Quitting stops every forward
    Given port forwards are running
    When the app quits
    Then every kubectl port-forward is stopped

  Scenario: kube-engine-S22 Calls have a deadline
    When the API server does not answer
    Then a read or delete passes --request-timeout, is killed after 30 s and fails with a timeout

  Scenario: kube-engine-S23 A dev or test run never reaches a real kubectl
    Given the environment pins the tools (COLIMA_PATH set or DESK_NO_DEFAULT_COLIMA=1)
    When kubectl is looked up
    Then only the folders of PATH are searched, never Homebrew's


  Scenario: kube-engine-S25 A forward that starts during a read of the forwards stays listed
    Given the list of forwards is being read (the page's tick)
    When a forward starts before that read answers
    Then the forward stays in the list: a read drops only the forwards it knew before it asked

  Scenario: kube-engine-S26 The figures of a pod
    When `top` is asked for a pod
    Then kubectl top pod <pod> -n <ns> --no-headers runs and "3m 12Mi" reads as 3 millicores and 12 MiB
    And "Metrics API not available" (no metrics-server) answers noMetricsServer, "metrics not available yet" answers notYet, any other failure throws

  Scenario: kube-engine-S27 A shell in a pod
    When `exec` is asked for a pod
    Then kubectl exec -it <pod> -n <ns> [-c <container>] -- sh -c "command -v bash >/dev/null 2>&1 && exec bash || exec sh" runs in a pseudo terminal (fake-kubectl: a small echo shell)
