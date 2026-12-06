# Spec: The engine of a new machine

Krunkit (libkrun) is the engine of new machines on Macs that can run it; Apple Virtualization stays one click away; existing machines never change engine. The capability is read once per app run and on Check Again or after Install Krunkit (`EngineClient`, `DefaultEngineFeature`). Ids `engine-S01` to `S12`. Accessibility ids: `machines-empty-engine-<control>`, `machines-sheet-engine-<control>`, `first-run-engine-<control>`, `machines-engine-<machine>`.

Words (one name per engine everywhere): "Lightweight (Krunkit)", "Compatibility (Apple Virtualization)", "Advanced (QEMU)"; badges "Krunkit", "VZ", "QEMU".

```gherkin
Feature: The engine of a new machine

  Scenario: engine-S01 The Mac is read once, the first missing piece in plain words
    Given the app reads Apple silicon, macOS 14 or later, Colima 0.10 or later, `limactl info` listing krunkit in vmTypes, and the krunkit program (`krunkit --version`), found by the same PATH rules as colima
    Then every piece there means eligible
    And else the first missing one is the answer: "Needs an Apple silicon Mac", "Needs macOS 14", "Needs Colima 0.10 or later", "Lima has no Krunkit driver", "Krunkit isn't installed"
    And the read never blocks the window; a private run may stand in for the Mac with FAKE_HOST_ARCH and FAKE_HOST_MACOS

  Scenario: engine-S02 The default machine on an eligible Mac is a Krunkit machine
    Given no machine and an eligible Mac
    Then the caption says "2 CPUs · 4 GB memory limit · 100 GB disk limit · Lightweight engine (Krunkit)" and on a second line "about 300 MB to download, 1 to 5 minutes" (T10: the one-click create is always the first, the image is not cached)
    And one line under it says "Gives unused memory back to your Mac. Intel-only images and folder sharing are slower." with an (i) whose popover says: unused memory goes back to your Mac while the machine keeps running; Intel-only (amd64) images run through emulation: slower, and some may not work (no Rosetta with this engine); sharing folders from your Mac is slower than with Apple Virtualization; read-only folder shares are not a security boundary
    And no reclaim number is shown anywhere (none is measured)
    And "Use Apple Virtualization instead" is a link on the same line
    When I press Create Default Machine
    Then Colima gets `--vm-type krunkit --mount-type sshfs` and no `--vz-rosetta` (Colima 0.10.3 passes 9p to Lima for any engine but vz, and Lima's krunkit driver refuses it: "field `mountType` must be `virtiofs` or `reverse-sshfs` for krunkit driver, got `9p`"; the fake refuses the same way)

  Scenario: engine-S03 Use Apple Virtualization instead
    When I press "Use Apple Virtualization instead"
    Then the caption says "Apple Virtualization engine", the line says "Runs Intel (amd64) images with Rosetta." and "Use Krunkit instead" goes back
    And Create Default Machine makes a vz machine with Rosetta

  Scenario: engine-S04 Krunkit is not installed
    Given an eligible Mac without the krunkit program
    Then the line says "Krunkit isn't installed." with Install Krunkit and "Use Apple Virtualization instead", and Create Default Machine waits
    And nothing installs by itself
    When I press Install Krunkit
    Then `brew install krunkit` runs, its steps (Download Krunkit, Install Krunkit) and Homebrew's latest line show, the Mac is read again, and the create makes a Krunkit machine
    And a failed install shows Homebrew's error and the failed step; without Homebrew the command shows with Copy Command

  Scenario: engine-S05 Not eligible
    Given an Intel Mac, macOS 13, an older Colima or a Lima without the driver
    Then new machines use Apple Virtualization and one line says why ("Krunkit needs macOS 14, so new machines use Apple Virtualization.") with Check Again

  Scenario: engine-S06 New Machine sheet: the Engine row
    When I open New Machine (or Customize…)
    Then the Engine group lists "Lightweight (Krunkit) · recommended", "Compatibility (Apple Virtualization)" and "Advanced (QEMU)", each with one line of what it is for
    And an engine the Mac cannot give is off with the reason; Krunkit missing shows Install Krunkit under it
    And the Rosetta toggle shows only under Compatibility; the mount type is virtiofs with Apple Virtualization, sshfs only with Krunkit, sshfs or 9p with QEMU
    And Customize… opens on the engine the empty page shows

  Scenario: engine-S07 Edit keeps the engine
    When I edit an existing machine
    Then the Engine row is read-only with "The engine is chosen when a machine is created. Make a new machine to use another."
    And no change of engine reaches Colima

  Scenario: engine-S08 The engine shows on the machine
    Then each machine row has a badge "Krunkit", "VZ" or "QEMU" (the row's value ends with "<badge> engine")
    And the Info tab says "Engine  Lightweight (Krunkit)" (from Colima's VM type of the machine)

  Scenario: engine-S09 First run says the same
    Given first run's machine step
    Then its caption and engine line are the empty page's, and Create Default Machine uses the engine it shows
    And Krunkit is installed from first run's tools step (settings-S41, D-040), not from the engine line: "Use Krunkit instead" without
      Krunkit goes back to that step, so first run has one install surface

  Scenario: engine-S10 The tools check (D-040)
    Then the app reads Colima (`colima version`), the docker command (`docker --version`), Krunkit (this capability) and brew by the same
      PATH rules; a private run with DESK_TOOLS_DIR looks only there, FAKE_BREW=missing hides brew
    And `brew install <formula>` runs one formula per call with HOMEBREW_NO_AUTO_UPDATE and HOMEBREW_NO_INSTALL_UPGRADE, and its failure names
      the formula with Homebrew's last line
```
