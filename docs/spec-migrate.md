# Spec: Migrate from Docker Desktop (D-042, parity C17, T11)

File > Migrate from Docker Desktop… copies images, volumes and containers from Docker Desktop into a Colima machine, as OrbStack's item of
the same name does. Feature `FeatureMigrate` (`MigrateFeature`, `MigrateSheet`, `MigrateWords`, `MigrateSurfaces`); the plan and the client
in DeskKit (`Domain/Migration.swift`, `Clients/MigrationClient.swift`); the copy in DeskEngine (`Docker/Migration/DockerMigration.swift`,
`StreamUpload.swift`); the live client in DeskBackend (`Live/MigrationClient+Live.swift`). Ids `migrate-S01` to `migrate-S08`.

Docker Desktop is only read. Its volumes are read through a short-lived helper container (`VolumeHelper`, label
`cx.castle.colima-desk.helper`, created with an image Docker Desktop already has, never started, removed after). When Docker Desktop has
no image at all, the helper pulls busybox there (the one case that leaves something behind; there are then no containers to copy either).

```gherkin
Feature: Migrate from Docker Desktop

  Scenario: migrate-S01 Finding Docker Desktop
    When the person chooses File > Migrate from Docker Desktop…
    Then the main window comes to the front with the sheet "Migrate from Docker Desktop" (SheetSurface, the app's sheet style)
    And Docker Desktop is found through its Docker context (desktop-linux, read from the context store of the person's Docker config, no docker CLI)
    And with no such context: "Docker Desktop is not installed" · "There is no Docker Desktop on this Mac to copy from."
    And with the context but no answer on its socket: "Docker Desktop is not running" · "Open Docker Desktop, then Check Again." [Cancel] [Check Again]

  Scenario: migrate-S02 The machine
    Then "Copy into" offers the running Docker machines; the default is the machine docker commands use, else default, else the first
    And with none running: "No Colima machine is running" · "Start a machine in Machines, then Check Again."

  Scenario: migrate-S03 What to copy
    Then three switches, all on: Images ("1 image · 100.7 MB, with their tags."), Volumes ("2 volumes · 59.8 MB, with their data."),
      Containers ("3 containers, made stopped, on their networks."), each line adding "<n> already on <machine>." when names are taken
    And names already on the machine are skipped and listed: "Already on default, so skipped: nginx:1.27, postgres:16."
      (an image when every one of its tags is there; a volume or container by name)
    And a container with a folder of the Mac warns: "<name> uses the folder <path> of your Mac. It works on Colima only when that folder is shared with the machine."
    And "Docker Desktop is only read. Its images, volumes and containers stay as they are." [Cancel] [Copy]; Copy is off when nothing is to copy

  Scenario: migrate-S04 Copy
    When the person presses Copy
    Then items go one at a time, images (smallest first), then volumes, then containers (Compose projects together)
    And an image is streamed: GET /images/{name}/get on Docker Desktop into POST /images/load on the machine, chunked, no temporary file;
      every platform the image has comes along (an amd64 image stays amd64); extra tags are tagged again when missing
    And a volume is made with the same name and labels (Compose's kept), then filled by a helper on each side: the tar of /volume from
      Docker Desktop's archive API into the machine helper's archive API at / (so it lands in its /volume mount); both helpers are removed
    And a container is re-created from inspect: image, command, entrypoint, environment, working directory, labels (Compose's: the group shows),
      exposed and published ports, restart policy, mounts (volumes by name, folders of the Mac by path), its user networks (made first when
      missing, same driver and labels, Docker picks the subnet); it is not started
    And progress shows as steps (StepProgressView): "Copy 1 image" / "Copying images… 1 of 1 · 22 MB" / "1 image copied", likewise for
      volumes and "Create 3 containers" / "Creating containers… 1 of 3" / "3 containers created"; a bar for the item's bytes; "item 2 of 6"

  Scenario: migrate-S05 Cancel
    When the person presses Cancel while copying
    Then the button reads "Stopping after this item…"; the item under way finishes (no half-copied image or volume)
    And the rest are listed "Not copied, as you stopped: …"; the title reads "Stopped copying to <machine>"

  Scenario: migrate-S06 One item fails
    Given Docker Desktop cannot give one item
    Then the copy goes on with the rest; the step reads "1 of 2 volumes copied" in red
    And the result lists "<name> was not copied: <the cause in plain words>" with what to do under it, and Docker's own message under
      Details; a volume half made on the machine is removed (EV3-05). The causes named: the machine's disk is full ("no space left"), a file
      too large for the copy or changed during it ("archive/tar: write too long"), Docker Desktop stopped during the copy, a name already
      taken on the machine; any other keeps Docker's message as the cause
    And the result offers [Try Again] beside [Done]: only the failed items copy again; the ones already copied are skipped

  Scenario: migrate-S09 Try Again copies the failed items only (EV3-05)
    Given a copy finished with one failed item
    When the person presses Try Again
    Then only that item copies again (the steps and "item n of m" run for it), the copied ones keep their check
    And when it succeeds the result reads "Copied to <machine>" with every item copied and no Try Again

  Scenario: migrate-S07 Done
    Then the result reads "Copied to <machine>" (or "…, with problems"), "<n> items copied. They are on the Containers, Images and Volumes pages." [Done]
    And after Done the pages show what arrived: the Compose group, the images (with their platform badge), the volumes

  Scenario: migrate-S08 The look
    Then the surfaces migrate.not-installed, not-running, finding, choose, copying, done, failed-one and cancelled render light and dark
```

Not built: the link in the Containers empty state when Docker Desktop's context exists (FeatureContainers belongs to another job this
round; the exact change is in the round's report).
