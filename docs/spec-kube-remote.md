# Spec: Kubernetes for a remote cluster, day to day (R07)

The owner's round 7 (`docs/backlog/v0.3/_work/r07-plan.md` in the ops repo, items R07-1, R07-2, R07-3 and old-4): his cluster has about
1550 pods in 53 namespaces; the Pods list could not scroll and cut the names; the Overview showed only two numbers. Colima Desk manages a
remote cluster the way Lens, k9s and OrbStack's Kubernetes view do: not every kind, the important ones done well, compact and native.
Ids `kube-remote-S01` to `S32`; the cases are `docs/test-cases-kube-remote.md` (`CASE-KRM-<n>`). The pages keep the ids of
`docs/spec-kubernetes.md` (`pods.*`, `services.*`); the new pages use `workloads.*`, `ingresses.*`, `configmaps.*`, `secrets.*`,
`nodes.*`, `events.*`.

```gherkin
Feature: The Pods list of a big cluster (R07-1)

  Scenario: kube-remote-S01 Thousands of pods scroll smoothly
    Given a cluster with 1550 pods
    Then the list draws only the rows on screen (a virtual list) and the page's work per frame does not grow with the number of pods
      (the rows, their order and the lookup by id are made once per change of the list, the filter, the search or the order)
    And the list scrolls to its last pod

  Scenario: kube-remote-S02 Names are readable
    Given nothing is selected
    Then the list takes the page's width with the columns Name, Namespace, Status, Ready, Restarts, Age and Node
    And a name too long for its column is cut in the middle (the start and the generated end stay), and the whole name shows on hover and
      in the detail's title
    And with a pod selected the list narrows to Name (over its namespace), Status, Restarts and Age, and the detail fills the rest

  Scenario: kube-remote-S03 Search
    When the person types in the search field above the list
    Then only pods whose name, namespace, node or status holds the words stay (case does not matter), and the count says so
    And "No pod matches" with the words shows when none does

  Scenario: kube-remote-S04 Sort by a column
    When the person presses a column title (Name, Namespace, Status, Restarts, Age, Node)
    Then the list sorts by it; a second press turns the order round; Status puts problems first; Age puts the newest first

  Scenario: kube-remote-S05 Failing pods stand out
    Then a pod that is failing (CrashLoopBackOff, Error, ImagePullBackOff, Failed, Pending for more than 5 minutes) has a red or orange mark
    And the count line says "1550 pods · 48 failing", and Sort & Filter offers Failing Only

  Scenario: kube-remote-S06 A quiet refresh
    Given the Pods page shows
    Then the cluster is read again every 15 seconds in the background, one read at a time; the list changes in place, the selection and
      the scroll stay, and nothing blinks

Feature: One pod, whole (R07-2)

  Scenario: kube-remote-S07 Overview of a pod
    When the person selects a pod
    Then the Info tab shows its status, age and uptime (since it started), node, IP, restarts, owner (ReplicaSet web-7d4b9c8f6d), QoS,
      labels and conditions, read with one call for that pod

  Scenario: kube-remote-S08 Containers and their env
    Then each container shows its image, state (Running, Waiting: CrashLoopBackOff), ready, restarts, ports, requests and limits
    And its env vars with their values; a value from a Secret or a ConfigMap shows where it comes from ("from Secret db · password"),
      never the value itself

  Scenario: kube-remote-S09 Logs
    Then the Logs tab follows the pod's log; a container picker shows for a pod with more than one container; Previous container reads
      the log before the last restart; a filter field keeps the lines that hold its words; Copy puts the lines shown on the clipboard

  Scenario: kube-remote-S10 Events of a pod
    Then the Events tab lists the pod's events, newest first, warnings marked

  Scenario: kube-remote-S11 YAML
    Then the YAML tab shows the pod as kubectl prints it, read-only, without managedFields, with Copy

  Scenario: kube-remote-S12 Run a command, or a shell in Terminal
    Given a running pod
    When the person types a command in the Exec tab and presses Run
    Then the command runs in the chosen container (kubectl exec -- sh -c) and its output and exit code show; a command that runs
      longer than a minute is stopped and says so
    And Open Shell in Terminal opens the system terminal on kubectl exec -it into the container (bash when it has it, else sh)

  Scenario: kube-remote-S13 Forward a port of a pod
    Given a running pod with a container port
    When the person presses Forward on the port
    Then a port-forward to the pod starts, the browser opens http://localhost:<port>, and the Forwarding list of the Info tab shows it with Stop

  Scenario: kube-remote-S14 Restart and Delete
    Then Restart asks "Restart pod web-1?" (its controller starts a new one) and Delete asks "Delete pod web-1?"; both delete the pod after
      the answer, and a pod with no controller says that it will not come back

Feature: More kinds (R07-3)

  Scenario: kube-remote-S15 Workloads
    Then the Workloads page lists Deployments, StatefulSets, DaemonSets, Jobs and CronJobs (a segmented picker), each with ready of
      desired ("2/3"), images and age; one not fully ready is marked; a CronJob shows its schedule and last run

  Scenario: kube-remote-S16 Scale
    When the person presses Scale on a Deployment or StatefulSet, picks a number and confirms
    Then kubectl scale runs, a toast says "Scaled web to 3", and the list is read again

  Scenario: kube-remote-S17 Rollout restart
    When the person presses Restart on a Deployment, StatefulSet or DaemonSet and confirms
    Then kubectl rollout restart runs and a toast says "Restarting web"

  Scenario: kube-remote-S18 The pods of a workload
    Then the detail of a workload lists its pods (same namespace and selector) with their status; pressing one opens it on Pods

  Scenario: kube-remote-S19 Services that cannot be opened (old-4)
    Given the service kubernetes (no selector), an ExternalName service or one with only UDP ports
    Then it has no Open button and its detail says why in one line; a forward that fails says it in plain words

  Scenario: kube-remote-S20 Ingresses
    Then the Ingresses page lists each ingress with its hosts, paths to services, class and address; Open opens its first host

  Scenario: kube-remote-S21 ConfigMaps
    Then the ConfigMaps page lists config maps with their keys; the detail shows each key and value

  Scenario: kube-remote-S22 Secrets: keys only
    Then the Secrets page lists secrets with their type and keys; no value is read with the list
    And Show on a key reads that one value and shows it until Hide, another secret or leaving the page; Copy copies it

  Scenario: kube-remote-S23 Nodes
    Then the Nodes page lists nodes with ready, roles, version, CPU and memory; with metrics-server the use shows too ("640m of 8 CPU")
    And a node that is not ready or cordoned is marked

  Scenario: kube-remote-S24 Events
    Then the Events page lists the events, newest first, with Warnings Only on by default for a big cluster (a toggle), and the object
      each is about

Feature: A stronger cluster Overview (R07-3)

  Scenario: kube-remote-S25 Cluster health at a glance
    Given a cluster target
    Then the Overview shows: nodes ready ("7 of 8 nodes ready", CPU and memory in use when metrics-server answers), workloads not fully
      ready (each a link to Workloads), failing pods (CrashLoopBackOff, Error, Pending over 5 minutes; each a link to Pods), the last
      warnings, the number of namespaces, and the server version
    And every number reads from one list per kind

  Scenario: kube-remote-S26 The same for a Colima machine with Kubernetes on
    Given a Colima machine with Kubernetes on and running
    Then its Overview shows the same cluster cards under the machine's own

  Scenario: kube-remote-S27 Reads do not block and do not multiply
    Then every read runs off the window's thread; a list is one kubectl call per kind (with --chunk-size=500), never one per row; a page
      reads only its own kind (and the namespaces)

  Scenario: kube-remote-S28 Failures in plain words
    Then a failed scale, restart, exec or reveal says what failed and what to do in a toast, never kubectl's message alone

  Scenario: kube-remote-S29 The big fake world
    Then the world k8s-big has the cluster sbase-dev with 1550 pods in 53 namespaces on eight nodes, some crashing, pending or finished,
      and fake-kubectl answers every kind of this spec from it

  Scenario: kube-remote-S30 The sidebar
    Then the Kubernetes group lists Workloads, Pods, Services, Ingresses, ConfigMaps, Secrets, Nodes and Events

  Scenario: kube-remote-S31 The Overview's headline follows what the cluster's lists answer (rc1 self-test E)
    Given a cluster connection whose test answered, but whose lists fail (the kubeconfig has no context of that name, a refusal)
    Then Overview's headline says "sbase-dev cannot be read" with an orange dot, never "sbase-dev answers" with a green one
    And no counts show (no "…" that never fills), and the reason stays as the line under the cards
    And a read that answers again (Refresh) says "sbase-dev answers" with a green dot and shows the counts

  Scenario: kube-remote-S32 Long lists and logs scroll, and say where they are (owner test of rc.1)
    Given 1550 pods, beside a pod's detail or with the whole width
    When the wheel or the trackpad moves over the rows
    Then the list scrolls (a row takes its own presses, never the wheel)
    And a thin indicator at the list's right edge shows where the view is; dragged, it moves the list; a press on its track jumps there
    And the Logs and Exec panes of a pod, and every log view, have the same indicator
```
