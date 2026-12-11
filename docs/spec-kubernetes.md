# Spec: Kubernetes, Pods and Services (K8S-T1)

The Kubernetes page: a Pods tab and a Services tab (the sidebar shows both as items of one page), a namespace filter, pod logs, delete pod, Open on a service, and the "Kubernetes is off" state. Ids `kubernetes-S01` to `S41` (docs/test-cases-kubernetes.md maps them to their CASE-K8S ids).

Accessibility ids: page `page-kubernetes`; controls `kubernetes-<control>`: `tab-pods`, `tab-services`, `namespace`, `refresh`, `row-<ns>/<name>`, `open-<ns>/<name>`, `logs`, `delete`, `delete-dialog-confirm`, `delete-dialog-cancel`, `enable`, `retry`, `info`, `close`.

Keyboard: Refresh Kubernetes (Cmd-R), Show Pods (Cmd-Option-1), Show Services (Cmd-Option-2), Show Logs of the selected pod (Cmd-L), Delete the selected pod (Cmd-Delete).

```gherkin
Feature: Pods

  Scenario: kubernetes-S01 The pod list shows name, status, restarts, age and node
    Given Kubernetes is on for the selected machine and it has 8 pods
    When the person opens the Kubernetes page
    Then the Pods tab lists every pod with its name, status word, restarts, age and node
    And a pod that is not ready shows an orange or red status

  Scenario: kubernetes-S02 The title row counts what is shown
    Given the page shows pods of all namespaces
    Then the subtitle reads "Pods · 8 in all namespaces"
    And with one namespace chosen it reads "Pods · 4 in kube-system"

  Scenario: kubernetes-S03 The namespace filter narrows the list
    Given pods of "default" and "kube-system"
    When the person chooses the namespace "default"
    Then only the pods of "default" are listed
    And the services list is narrowed the same way

  Scenario: kubernetes-S04 All namespaces shows everything again
    Given the namespace "default" is chosen
    When the person chooses "All namespaces"
    Then every pod is listed again

  Scenario: kubernetes-S05 Selecting a pod shows its details
    When the person selects a pod
    Then a detail pane shows namespace, status, ready containers, restarts, IP, node, containers and age
    And pressing the row again, or Close, clears the selection

  Scenario: kubernetes-S06 Pod logs stream into the Logs tab
    Given a pod is selected
    When the person presses Logs
    Then the log lines of the pod appear in order and the stream follows

  Scenario: kubernetes-S07 Leaving the logs stops the stream
    Given the logs of a pod are showing
    When the person goes back to Info, selects another pod or leaves the page
    Then the stream is cancelled and the lines are cleared

  Scenario: kubernetes-S08 Delete asks first
    Given a pod is selected
    When the person presses Delete
    Then a dialog asks "Delete pod web-7d4b9c8f6d-2xkqj?" with Delete and Cancel
    And nothing is deleted yet

  Scenario: kubernetes-S09 Confirming deletes the pod
    Given the delete dialog is open
    When the person presses Delete
    Then the pod is deleted, leaves the list and a toast says "Deleted pod web-7d4b9c8f6d-2xkqj"
    And the cluster is read again: the replacement its controller makes shows (a ReplicaSet's under a new name, a StatefulSet's such as redis-0 under the same name)

  Scenario: kubernetes-S10 Cancel keeps the pod
    Given the delete dialog is open
    When the person presses Cancel or Escape
    Then the pod stays and the dialog closes

  Scenario: kubernetes-S11 A failed delete says why
    Given the cluster refuses the delete
    When the person confirms
    Then the pod stays and a toast gives the one-sentence reason

Feature: Services

  Scenario: kubernetes-S12 The service list shows name, type, cluster IP and ports
    When the person opens the Services tab
    Then every service of the chosen namespace shows name, type, cluster IP and ports such as "80:30080/TCP"

  Scenario: kubernetes-S13 Open forwards a port and opens the page
    Given the service "web" listens on port 80
    When the person presses Open
    Then a port forward to port 80 starts
    And the browser opens http://localhost:<local port>
    And a toast says "Forwarding localhost:<local port> to web:80"

  Scenario: kubernetes-S14 Open again reuses the forward
    Given a forward to "web" port 80 is already running (its kubectl is alive: a dead one is not reused, S28)
    When the person presses Open
    Then no second forward starts and the browser opens the same address

  Scenario: kubernetes-S15 A service without a port or a failed forward says so
    Given a service has no TCP port, or the forward fails
    Then Open is dimmed in the first case, and a toast gives the reason in the second

Feature: Page states

  Scenario: kubernetes-S16 Kubernetes is off for the machine
    Given the selected machine has Kubernetes off
    Then the page says "Kubernetes is off for <machine>" and "Kubernetes runs inside a Colima machine and is turned on for each machine. Turn it on and <machine> restarts with a small cluster."
    And it offers [Turn On Kubernetes] (id kubernetes-turn-on, in place: kubernetes-S38) and the link Machine Settings… (id kubernetes-enable)

  Scenario: kubernetes-S16b The page is always reachable; a connection without Kubernetes gets a notice (O4)
    Given the chosen connection is not a Colima machine (an SSH host without Colima, or this computer with Docker only)
    Then Pods and Services open with "<host> has no Kubernetes" and the actions of notices-S02 and notices-S03 (docs/spec-notices.md)
    And on a Colima machine with Kubernetes off, S16 stands word for word and gains the button Switch to a Cluster… (notices-S04)

  Scenario: kubernetes-S17 Machine Settings… opens the edit sheet with Kubernetes on
    When the person presses Machine Settings… (id kubernetes-enable)
    Then the Machines page opens with the edit sheet of the machine and Kubernetes switched on (through the Navigator)

  Scenario: kubernetes-S18 Loading and errors
    Then while pods load the page shows a loading line
    And when loading fails an error screen gives the sentence, Details and Try Again
    And Try Again loads again

  Scenario: kubernetes-S19 Empty lists and a changed machine
    Given a namespace without pods or services
    Then the list says "No pods here" or "No services here"
    And when the selected machine changes, the namespace filter and selection reset and the page loads that machine

  Scenario: kubernetes-S20 The page commands work from the menu
    When the person chooses Refresh Kubernetes, Show Pods, Show Services, Show Pod Logs or Delete Pod from the menu (or its keys)
    Then the page does what the matching button does, on the selected pod

  Scenario: kubernetes-S21 An answer for the machine that was left never shows
    Given a load is slow and the person changes the machine, or presses Refresh twice
    Then only the last load fills the lists, and leaving the page cancels a load in flight

  Scenario: kubernetes-S22 Failed or empty logs say so
    When the log stream fails
    Then the Logs tab says "Logs could not be read" with the reason and Try Again
    And a stream that ends without a line says "No log lines yet"

  Scenario: kubernetes-S23 Forwards can be seen and stopped
    Given Open started a forward for a service
    Then the service's details list it under "Forwarding" with a Stop button
    And Stop ends the forward and the row goes
    And forwards stay when the person leaves the page or changes machine; they end with Stop, or when the app quits (the backend ends them)

  Scenario: kubernetes-S24 The layout is the list pages' layout
    Then the title is "Pods" or "Services" (the sidebar row), the list is the 352 wide column, and the detail pane fills the rest
    And with nothing selected the pane says "No Selection"
    And when Kubernetes is off the column shows the helm icon, the sentence and Enable

  Scenario: kubernetes-S25 A toast does not outlive the page
    When the person leaves the page within three seconds of a toast
    Then the toast is gone when the page comes back

  Scenario: kubernetes-S26 A namespace change clears every hidden selection
    Given a selected pod and a selected service
    When the namespace filter hides them
    Then neither stays selected

  Scenario: kubernetes-S27 Back on the page it reads again
    Given the page was read before
    When the person comes back to it
    Then it shows what it had and reads again without the loading screen
    And a machine that stopped meanwhile shows "Machine is stopped" (S29); a machine that came back shows its lists again

  Scenario: kubernetes-S28 A forward whose kubectl died is not kept or reused
    Given a forward's kubectl ended on its own (the pod went, the port closed)
    Then at the next check (every 2 seconds while the page shows, and on each load) the forward leaves the "Forwarding" list
    And a toast says "Forwarding localhost:<local port> to <service>:<port> ended: <kubectl's reason>"
    And Open on that service starts a new forward instead of opening the dead port

  Scenario: kubernetes-S29 The machine stopping while the page shows
    Given the page shows the pods or services of a running machine
    When the machine stops (in the app, in cdesk or in a terminal)
    Then the machine's event stream ends, as on Containers, the machine list is read again and the page is read again
    And the page says "Machine is stopped", "Start <machine> to see its pods and services.", with Open Machines (id kubernetes-machine-stopped)

  Scenario: kubernetes-S30 Pod Age keeps counting
    Then a pod's Age (list and details) is counted to the current date, refreshed on every load and every 2 second tick while the page shows

  Scenario: kubernetes-S31 Logs of the previous container
    Given a pod that has restarted (restarts above 0)
    Then its Logs tab has a "Previous container" checkbox (id kubernetes-logs-previous)
    And ticking it shows the logs of the container before the restart; another pod or leaving the tab unticks it

  Scenario: kubernetes-S32 Open on a TLS port uses https
    Given the service port is 443 or 8443
    When the person presses Open
    Then the browser opens https://localhost:<local port>; every other port opens http

  Scenario: kubernetes-S33 A forward's Stop button has a stable id
    Then the Stop button of a forward is kubernetes-stop-forward-<service>-<port>, the same on every run
  Scenario: kubernetes-S34 A machine that is still stopping says Stopping
    Given the read fails because the machine is not running, and Colima says the machine is stopping
    Then the page says "Stopping…" with Open Machines (id kubernetes-machine-stopping), and "Machine is stopped" once Colima says stopped
  Scenario: kubernetes-S35 An Open that cannot start a forward is never silent
    Given the service is no longer listed, or no machine is selected, or the forward fails
    When the person presses Open
    Then a toast says why and what to do next (Refresh, the Machines page, install kubectl), and no forward is listed
    And a forward that did start stays listed while the page reads the forwards again (kube-engine-S25)

  Scenario: kubernetes-S36 Engine off: one calm state centred in the page (T12)
    Given the shell's engine state for the picked machine is not running
    Then Pods and Services show the engine-off state centred in the page (ids `pods-engine-off` or `services-engine-off`, `-engine-starting` while starting), with the same words as every Docker page and the noun "pods" or "services"
    And a stopped machine offers [Start default] in place; no machine offers [Create Default Machine] and Customize…
    And nothing is read from the cluster while the engine is known to be off; when it runs, the cluster is read (Loading only after 300 ms)
    And Docker refusing while the machine stops keeps what is shown; "Kubernetes is off for this machine" is centred in the page too

Feature: Pods parity with OrbStack (K1)

  Scenario: kubernetes-S38 Turn On Kubernetes in place
    Given Kubernetes is off for the selected machine
    When the person presses Turn On Kubernetes
    Then the page asks "Turn on Kubernetes for <machine>?" / "<machine> restarts with a small Kubernetes cluster inside it. Its containers stop while it restarts." [Cancel] [Turn On] (id kubernetes-turn-on-dialog); Cancel changes nothing
    And Turn On edits the machine with its own settings and Kubernetes on (MachinesClient.config, then edit), never a trip to Machines
    And the page shows "Turning on Kubernetes for <machine>…" with the operation's steps and the time so far (id kubernetes-turn-on-progress) until the cluster's first answer, then the pods and a toast "Kubernetes is on for <machine>"; no off state or error flashes in between
    And a failed edit says "Couldn't turn on Kubernetes: <Colima's message>." (id kubernetes-turn-on-error) with [Try Again], which asks again

  Scenario: kubernetes-S39 Sort & Filter the pods
    Given the Pods list
    Then a Sort & Filter menu (id kubernetes-sort-filter) sorts by Name (the default; then namespace), Status (problems first: failing, not ready, pending, running, completed) or Age (newest first)
    And shows All Pods (the default, as OrbStack's lists open) or Running Only; a hidden selected pod is unselected; Running Only with none running says "No running pods" with [Show All Pods]

  Scenario: kubernetes-S40 The pod's Terminal tab
    Given a selected running pod
    When the person opens the Terminal tab (or Container > Open Pod Terminal)
    Then a shell opens in the pod's first container (kubectl exec -it, bash when the image has it, else sh) in the app's terminal pane; another pod or tab ends it
    And a pod that is not running says it has no shell until it runs

  Scenario: kubernetes-S41 The pod's Stats tab
    Given a selected pod
    When the person opens the Stats tab
    Then CPU (percent of one CPU, with the millicores) and Memory show from metrics-server (kubectl top pod), read again every few seconds while the tab shows
    And with no metrics API one calm line says "Stats need metrics-server, which this cluster doesn't run."; a pod with no sample yet says so; any other failure says "Stats could not be read: <why>."

  Scenario: kubernetes-S42 One notice before Kubernetes turns on or off (owner review T2, T4)
    Given a running machine
    When the person turns Kubernetes on or off (Kubernetes pages' Turn On or the toolbar's power button, the Machines Edit sheet, the Info row)
    Then one notice, the same words everywhere, says the machine restarts, its containers stop for about a minute and come back, and the first
      time Colima downloads Kubernetes (k3s, about 240 MB); Turn On / Turn Off and Cancel; Cancel changes nothing
    And after Turn Off the pages say "Kubernetes is off for default" with Turn On Kubernetes

  Scenario: kubernetes-S43 Real progress while Kubernetes turns on (owner review T3)
    Given Kubernetes turning on for a machine
    Then the steps are Restart the machine, Start Docker, Download Kubernetes ("Downloading Kubernetes · 42 of about 240 MB", measured from the
      files growing in Colima's cache), Start Kubernetes; never a step that names the Linux image
    And the step view says once "Colima downloads and starts Kubernetes; Colima Desk shows its progress."
    And every Docker and Kubernetes page shows one calm line "default is restarting to turn on Kubernetes" with the step and the time

  Scenario: kubernetes-S44 Services that cannot be opened (owner review T5)
    Given a service without a selector (like kubernetes), an ExternalName service, or only UDP ports
    Then its Open is dimmed with a help tag saying why, and the detail says it in one line
    And a port-forward that fails shows plain words in the toast ("Couldn't open web: it has no pods behind it.") with kubectl's text under
      Details in the service's detail, never kubectl's message alone

  Scenario: kubernetes-S45 Finished pods folded at the end (owner's last notes, T2)
    Then on Pods the pods that finished (Succeeded, Failed, Completed: a Job's pods such as k3s's helm installs) sit under "Finished" with
      their count at the end, folded at first; one press shows them, another folds them and closes a selected one's detail
    And the choice is kept in the app's settings suite; with nothing but finished pods the page says "No pod is running." above the header
    And Services are not folded

Feature: Clusters from a kubeconfig file, and why a cluster does not answer (Rust app, v0.3)

  Scenario: kubernetes-S46 A cluster from a kubeconfig file shows like a Colima cluster
    Given the picked target is a context of a kubeconfig file (for example eks-staging), not a Colima machine
    When the person opens Pods or Services
    Then the page lists its namespaces, pods and services exactly like a Colima cluster, and the toolbar names the context
    And there is no Turn Off and no Machine Settings… (the app does not own that cluster); a delete, a Turn On notice or a forward names the cluster (the delete question is "Delete pod web-1?" and its text says "from eks-staging")
    And the namespace chosen is kept per cluster: coming back to eks-staging shows the namespace it had, and another cluster has its own
    And platform note: on Linux the kubeconfig is $KUBECONFIG or ~/.kube/config; Open uses xdg-open; the Terminal tab opens bash or sh in the pod's first container, as on macOS

  Scenario: kubernetes-S47 An expired token says so and how to sign in again
    Given the cluster refuses the credentials (a token, or a cloud login such as aws sso login or gcloud auth login, has expired)
    Then the page says "The login for <cluster> has expired" and "Sign in to <cluster> again with the tool that made the login (for example aws sso login or gcloud auth login), then press Try Again."
    And it offers [Try Again] (id kubernetes-retry), which reads the cluster again; nothing else is dimmed or hidden behind it
    And the same words show on Pods and on Services

  Scenario: kubernetes-S48 No kubectl says what to install
    Given kubectl is not on this computer
    Then the page says "kubectl is not installed" and "Pods and services are read with kubectl. Install kubectl, then press Try Again."
    And it offers [Try Again] (id kubernetes-retry); the page never shows an empty list in its place
    And platform note: on Linux the sentence names the package manager of the distribution only as "your package manager"; the app installs nothing

  Scenario: kubernetes-S49 An unreachable cluster says which one and what to check
    Given the cluster does not answer (the host is down, the VPN is off, the port is closed)
    Then the page says "<cluster> did not answer" and "Check that you are online and on the right network, then press Try Again."
    And Details shows the reason the cluster gave, and [Try Again] reads again (id kubernetes-retry); the words never carry an error code

  Scenario: kubernetes-S50 The namespace filter is kept per cluster
    Given the namespace "kube-system" chosen on one cluster
    When the person switches to another cluster and back
    Then the first cluster shows "kube-system" again and the other shows its own choice (All namespaces at first)
    And a namespace that no longer exists in the cluster falls back to All namespaces

  Scenario: kubernetes-S51 A target that has no cluster says so
    Given the picked target is a Docker host (an SSH or TCP engine) or no target at all
    Then Pods and Services say "<target> has no Kubernetes cluster" with "Choose a Colima machine or a kubeconfig cluster in the target menu." and offer nothing to press

```


## Targets and auth plugins (ENG-005, v0.3)

The Kubernetes page works on any **kubeconfig file and context**, not only a Colima machine's cluster. A Kubernetes target is `kube/<context>` (a context of the default kubeconfig: `KUBECONFIG`, else `~/.kube/config`), `kube/<file>#<context>` (a context of another file) or `colima/<profile>` (the machine's own cluster: context `colima`, or `colima-<profile>`).

```gherkin
Feature: Kubeconfig file and context targets

  Scenario: kube-engine-S28 Every call names the file and the context
    Given the target kube/~/work/team.yaml#gke-prod
    When the engine lists pods, reads services, deletes, follows logs, opens a terminal, forwards a port or reads top
    Then kubectl runs with --kubeconfig <that file> --context gke-prod, and the default kubeconfig adds no --kubeconfig (kubectl reads KUBECONFIG itself)

  Scenario: kube-engine-S29 Auth plugins are found as a login shell finds them
    Given the app started from a desktop launcher with a short PATH, and the kubeconfig calls gke-gcloud-auth-plugin, aws or kubelogin
    Then kubectl gets the PATH of the app, then the PATH of the login shell ($SHELL -l -i -c), then the usual tool folders
    And a plugin that is still missing is named: "The sign-in tool gke-gcloud-auth-plugin for gke-prod is not installed"

  Scenario: kube-engine-S30 Failures read plainly
    Then no kubectl says "kubectl is not installed" with how to install it
    And a cluster that does not answer says "The cluster <context> does not answer" (host-unreachable)
    And an expired token or login says "The credentials for <context> have expired" (kube-auth-expired) with the way to sign in again
    And a refusal says "The cluster <context> refused this: <kubectl's sentence>" (permission-denied)
    And a context that is not in the file says so, and for a Colima machine says "Kubernetes is off on <machine>"
```
