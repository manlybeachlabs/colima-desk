# Spec: context, settings and system engine (ENG-T6)

Docker and Kubernetes contexts read and switched without the docker CLI, the app's settings, launch at login, the host's resources and the colima executable. Ids `context-settings-engine-S01` to `S20`.

```gherkin
Feature: Docker contexts

  Scenario: context-settings-engine-S01 Docker contexts are listed with the current one marked
    Given a Docker config folder with the contexts "colima" and "colima-work" in its store
    Then the list holds "default", "colima" and "colima-work" with their endpoints
    And exactly one is marked current

  Scenario: context-settings-engine-S02 Without a current context the default is current
    Given a Docker config folder without a config file
    Then "default" is current

  Scenario: context-settings-engine-S20 The environment overrides the config file, as the docker CLI does
    Given DOCKER_CONTEXT is set
    Then that context is current, whatever the config file says
    Given DOCKER_HOST is set and DOCKER_CONTEXT is not
    Then "default" is current (docker: "DOCKER_HOST environment variable overrides the active context"), also when the config names a context that no longer exists

  Scenario: context-settings-engine-S03 Using a context writes it and keeps the rest of the config
    Given a config file with other settings and a current context "colima"
    When the person uses "colima-work"
    Then the config file names "colima-work" as current and keeps its other settings

  Scenario: context-settings-engine-S04 An unknown Docker context is refused and nothing changes
    When the person uses "nope"
    Then it fails with a message that names the context
    And the config file is as it was

  Scenario: context-settings-engine-S05 Using the default removes the current context setting
    Given the current context is "colima"
    When the person uses "default"
    Then the config file has no current context and "default" is current

  Scenario: context-settings-engine-S06 A broken context entry is skipped
    Given a context folder whose meta file is not valid
    Then the other contexts are still listed

Feature: Kubernetes contexts

  Scenario: context-settings-engine-S07 Kube contexts are listed with the cluster address
    Given a kubeconfig with the contexts "colima" and "colima-work"
    Then both are listed with the server of their cluster and the current one is marked

  Scenario: context-settings-engine-S08 Using a kube context rewrites only the current context line
    When the person uses "colima-work"
    Then the kubeconfig names it as current and every other line is unchanged

  Scenario: context-settings-engine-S09 An unknown kube context is refused and nothing changes
    When the person uses "nope"
    Then it fails with a message that names the context and the file is as it was

  Scenario: context-settings-engine-S10 Several kubeconfig files are read together
    Given KUBECONFIG names two files
    Then the contexts of both are listed

  Scenario: context-settings-engine-S11 Without a kubeconfig there are no kube contexts
    Then the list is empty and nothing fails

Feature: Settings and launch at login

  Scenario: context-settings-engine-S12 Nothing stored gives the default settings
    Then the settings are the defaults

  Scenario: context-settings-engine-S13 Saved settings come back and suites are separate
    When settings are saved in one suite
    Then loading them in that suite returns them and another suite still has the defaults

  Scenario: context-settings-engine-S14 Launch at login reads the system state
    Then enabled reads as on; disabled and "needs approval" read as off

  Scenario: context-settings-engine-S15 Switching launch at login registers once and fails in words
    When the person turns it on twice, then off
    Then the system is asked to change only when the state differs
    And when macOS refuses, the error says where to allow it

Feature: Host

  Scenario: context-settings-engine-S16 Host resources
    Then the CPU count and memory are positive

  Scenario: context-settings-engine-S17 The colima executable is found in a fixed order
    Then COLIMA_PATH wins when set (so a test run never reaches a real colima), then the path from Settings, then PATH, then Homebrew's folders
    And when COLIMA_PATH is set (even to a missing file) or DESK_NO_DEFAULT_COLIMA=1, Homebrew's folders are never tried
    And when none exists it is absent

Feature: cdesk context

  Scenario: context-settings-engine-S18 cdesk context show
    Then it prints the current Docker and Kubernetes context and both lists, or JSON with --json

  Scenario: context-settings-engine-S19 cdesk context use <machine>
    When the person runs it for the machine "work"
    Then Docker (and Kubernetes, when it has the context) switch to "colima-work"; for "default" to "colima"
    And an unknown machine fails with exit status 1 and changes nothing
    And a machine without a Docker context yet fails with "has no Docker context yet" and changes nothing
    And when the Kubernetes switch fails, Docker is put back
```
