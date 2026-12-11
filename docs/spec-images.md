# Spec: Images page (RES-T1a, RES-001 to RES-002)

The Images page lists the images of the selected machine and lets the person search, sort, delete, prune and pull. It runs on the fake world through `ImagesClient`. Scenario ids `images-S01` to `images-S20`; the cases are in `docs/test-cases-images.md`.

```gherkin
Feature: Images list

  Scenario: images-S01 The list shows one row per image tag
    Given the machine "default" has 12 images
    When the person opens the Images page
    Then each row shows the repository, the tag, the size, when it was created and how many containers use it
    And the subtitle says "12 images · 2.9 GB"

  Scenario: images-S02 A dangling image shows as none
    Given an image has no tag
    Then its row shows "<none>" as repository and tag, and its short id under it

  Scenario: images-S03 The page says it is loading
    When the list is being fetched
    Then a loading note shows and the toolbar buttons that need a list are dimmed
    And back on the page, an error of the same machine stays on screen while the list is read again (no loading note)

  Scenario: images-S04 No images
    Given the machine has no images
    Then the page says "No images yet" with a "Pull Image" button

  Scenario: images-S05 The list cannot be read
    Given the machine is stopped or the engine does not answer
    Then an error screen shows the problem in one sentence, with Details and "Try again"
    And "Try again" fetches the list again

  Scenario: images-S06 Search narrows the list
    When the person types "post" in the search field
    Then only rows whose repository, tag or id contain "post" stay
    And the subtitle says "1 of 12 images"

  Scenario: images-S07 Search with no match
    When the person types "zzz"
    Then the page says "No images match" with the search text, and "Clear search" brings the list back

  Scenario: images-S08 Sort by a column
    When the person presses the "Size" column header
    Then the rows sort by size, biggest first
    And pressing it again reverses the order, and the header shows an arrow
    And sorting by Repository, Created or In use works the same way

  Scenario: images-S09 Selecting a row shows its details
    When the person selects a row
    Then a details strip shows the full id, tag list, architecture (only when it is known), size, created date and the names of the containers using it, each a button that opens that container
    And pressing Escape or the row again clears the selection

Feature: Delete and prune

  Scenario: images-S10 Delete an unused image
    Given an image that no container uses
    When the person presses Delete on its row
    Then a dialog asks "Delete redis:7?" and says how much space it frees
    And on Delete the image leaves the list and a toast says "Deleted redis:7"
    And on Cancel nothing changes
    And deleting one tag of an image that has other tags removes that tag only (like `docker rmi redis:7`); the image goes with its last tag, and a dangling image goes by id

  Scenario: images-S11 Delete is blocked while containers use the image
    Given "nginx:1.27" is used by 2 containers
    When the person presses Delete on its row
    Then a dialog says "nginx:1.27 is in use" and "2 containers use it. Remove them first."
    And "Show containers" opens the Containers page, "OK" closes the dialog, and the image stays

  Scenario: images-S12 A delete that fails says why
    Given the engine refuses to delete an image
    Then the dialog closes, the list stays, and a toast gives the reason in one sentence

  Scenario: images-S13 Prune asks first and says what it will free
    When the person presses "Prune Unused"
    Then a dialog says how many unused images and how much space it would free
    And it offers "Also remove unused images that have a tag", off by default
    And with nothing to prune the button says so and no dialog opens

  Scenario: images-S14 Prune shows the space freed
    When the person confirms the prune
    Then the removed images leave the list
    And a note says "Freed 88 MB · 1 image removed" until dismissed

Feature: Pull image

  Scenario: images-S15 The Pull Image sheet searches and takes any reference
    When the person presses "Pull Image"
    Then a sheet opens with a field "Image"
    And typing "post" lists matching Docker Hub images with a short description
    And typing a full reference such as "ghcr.io/acme/app:2.0" is accepted as it is
    And an empty or malformed reference keeps "Pull" dimmed and says why

  Scenario: images-S16 The tag picker lists tags of the chosen image
    When the person picks "postgres" from the results
    Then its tags load into a picker with "latest" first
    And choosing a tag sets the reference to "postgres:<tag>"

  # Rust app, owner round 2: Pull closes the sheet at once and the pull is a row in the list (images-S38). The sheet's progress below is the Swift app's, until it follows.
  Scenario: images-S17 Pull shows progress for every layer
    When the person presses Pull
    Then each layer shows its state ("Waiting", "Downloading 4 MB of 8 MB", "Done") with a bar
    And an overall line says what is going on, and the sheet cannot be closed by mistake
    And when it finishes the sheet says "Pulled postgres:16", the list reloads and the new image is in it

  Scenario: images-S18 A failed pull says why and can be retried
    Given the repository does not exist
    Then the sheet says "Can't find acme/does-not-exist" and "Check the name, or sign in with docker login for a private image." (a network failure: "Check your internet connection and try again."), with Docker's own text under Details; it keeps the reference, and "Try Again" restarts
    And the sheet's dismiss button says Cancel (never Close) before and after a failure

  Scenario: images-S19 Cancel a pull, and the list follows the machine
    When the person presses Cancel while pulling
    Then the pull stops and the sheet returns to the form
    And when the selected machine changes, the page fetches that machine's images

  Scenario: images-S21 The machine stops under the open page
    Given the page lists images
    When the machine stops
    Then the list stays while Docker refuses, and the engine-off state shows as soon as the shell sees the stop (never "Cannot reach Docker" in between); the list comes back quietly when the machine runs

  Scenario: images-S22 Docker Hub cannot be reached
    Given the pull sheet searches Docker Hub as the person types
    When the search fails (no network, or a rate limit)
    Then the sheet says "Offline: Docker Hub cannot be reached. Type a full image name to pull." (a rate limit says so in its own words) and a full name still pulls
    And development and the live smoke use the fake hub of the env (DESK_FAKE_HUB=canned|offline), never the real Docker Hub

  Scenario: images-S20 Every menu item of the page does something
    When the person chooses Pull Image, Prune Unused Images, Delete Image, Refresh Images or Search Images
    Then the page pulls, prunes, deletes the selected image, refreshes, or puts the cursor in Search
Feature: Engine off (T12, every Docker page)

  Scenario: images-S24 The page shows the one engine-off state, never a flash
    Given the shell's engine state for the picked machine is not running
    Then the page shows the engine-off state centred under its title row, whatever the list did last (ids `images-engine-off`, or `images-engine-starting` while starting or creating)
    And a stopped machine says "default is stopped" · "Docker runs inside this machine. Start it to see your images." with [Start default] and "Machines…" (and "work is running." [Show work] when another runs)
    And no machine says "No Colima machine yet" with [Create Default Machine] (the recommended machine, D-037) and "Customize…" (New Machine with the name default)
    And Colima not installed says so with `brew install colima` and [Check Again]; a failed start says "default didn't start" with Colima's message and [Try Again]
    And while starting or creating the same layout shows the step line ("Starting Docker… 0:12") and no buttons
    And before the shell's first machines read the page shows nothing (no Loading, no "No machine")
    And a machine known to be off is not asked for its images

  Scenario: images-S25 Quiet loads
    Then Loading ("Loading images…") shows only for a load from nothing that takes longer than 300 ms
    And appearing again, Docker events, the engine coming back and a refresh of a shown list keep what is shown while they read again
    And Docker refusing (unreachable, machine not running) while the machine stops keeps what is shown: the engine-off state speaks once the shell sees the stop; only a refusal that lasts 10 s while the engine still reads as running is an error screen

  Scenario: images-S26 Run an image
    When the person chooses "Run…" on an image row's menu, or "Run…" in the image's detail (id `images-run`)
    Then the Containers page opens the New Container sheet with that image (`new?image=<ref>`)

  Scenario: images-S28 The gap between Colima and Docker stays calm
    Given the person started the machine and Colima says running
    When Docker does not answer yet
    Then the page keeps "Starting Docker…" and asks again each second, never a blank or an error
    And after 60 s of refusals it says so in plain words

  Scenario: images-S29 Architecture badge
    Given an image built for another architecture than the machine's
    Then its row carries a small badge with that architecture ("amd64")

  # Rust app, owner round 2: Import is a row in the list, no sheet stays open (images-S40).
  Scenario: images-S30 Import an image
    When the person chooses Import… (⇧⌘I) and picks a docker save archive
    Then a sheet shows the bytes sent, then names what Docker loaded, and the list is read again
    And a bad archive says why in plain words, with Choose Another File…

  Scenario: images-S31 Image detail tabs
    Given an image is selected
    Then the detail has Info, Terminal and Files tabs
    And Terminal opens a shell in a temporary container of the image; Files browses a created, never started one
    And the temporary container is removed when the tab, the row or the page changes

  Scenario: images-S32 Used by links read in light and dark (r2-polish)
    Given an image used by containers is selected
    Then Info's "Used by" names each container as a link in the link colour (the accent with 4.5:1 on the page), never the white ink of a
      filled button; pressing one shows the container

  Scenario: images-S33 Unused images folded at the end (owner's last notes, T2)
    Then the images a container uses come first under "In Use"; the unused ones (dangling too) sit under "Unused" with their count at the
      end, folded at first; one press shows them, another folds them and closes a selected one's detail
    And the choice is kept in the app's settings suite and read again when the page shows
    And a search shows its matches inside the fold; with no image in use the page says "No image is in use." above the header

```

## Keyboard

One key map on Images, Volumes and Networks: Command-N New (Pull Image here), Command-R Refresh, Command-Delete the selected one (off while Search has the keyboard), Shift-Command-K Prune, Escape closes the panel or clears the selection.


| Keys | Action |
|---|---|
| Cmd-N | Pull Image (File menu) |
| Cmd-Delete | Delete the selected image (off while Search has the keyboard) |
| Cmd-Shift-K | Prune Unused |
| Cmd-F | Focus the search field |
| Cmd-R | Refresh the list |
| Escape | Close sheet or dialog, else clear the selection |

## Accessibility ids

`page-images`, `images-search`, `images-pull`, `images-prune`, `images-refresh`, `images-sort-<repository|size|created|inuse>`, `images-row-<short id>-<tag>`, `images-delete-<short id>`, `images-details`, `images-retry`, `images-clear-search`, `images-prune-note-dismiss`, `images-delete-confirm` (dialog id; its buttons `-confirm`, `-cancel`), `images-blocked`, `images-prune-confirm`, sheet: `images-pull-sheet`, `images-pull-reference`, `images-pull-result-<n>`, `images-pull-offline`, `images-pull-tags`, `images-pull-start`, `images-pull-cancel`, `images-pull-close`, `images-pull-retry`, `images-pull-layer-<id>`.

## Rust app (v0.3): platform notes and added scenarios

The Rust page (`crates/desk_ui/src/images`, state in `crates/desk_state/src/images.rs`) is the same page as the Swift one. Differences that come from the platform, all on purpose:

- **Import takes a path.** There is no portable file picker, so Import opens a sheet with a path field; the Import button is off while it is empty. Pressing Import closes it at once and the load is a row in the list (images-S40).
- **Slow work runs in the list, not in a sheet** (owner round 2; the rule is in [rust-page-contract.md](rust-page-contract.md), "Work that takes time"). The Pull sheet keeps the search, the tags and the check of the name; its Pull button closes it at once. The pull and the import are jobs of the window (`desk_state::jobs`), so they go on while the person opens other pages and sheets, and the row is there when the person comes back. Where each job's words and buttons live: images-S38 to images-S41. The Swift app keeps the progress in the sheet until it follows.
- **The Terminal tab is a placeholder** until the kit terminal view lands (marked `KIT-SWAP` in the code); Info and Files are complete.
- **Engine-off is read from the error.** A stopped machine or an unreachable Docker gives "<machine> is stopped" with Start; a missing machine gives "No Colima machine yet"; a missing Colima gives "Colima is not installed". Start calls the machines client, then the list is read again.
- **Run opens New Container** on the Containers page with the reference as the selection `new?image=<reference>`.
- **Dates** use the system clock for "3 days ago".
- The test ids are `images-<thing>` (a dash), the shape the Rust driver reads; the Swift ids above keep their own shape.

```gherkin
  Scenario: images-S34 Import asks for a path (Rust)
    Given the list is loaded
    When Import Image is pressed
    Then a sheet asks for the archive path; Import is off while the field is empty
    And with a path, Import closes the sheet at once and the load is a row in the list (images-S40)

  Scenario: images-S35 Terminal tab placeholder (Rust)
    Given an image is selected
    When the Terminal tab is chosen
    Then the pane says a shell opens in a temporary container of the image, until the kit terminal view replaces it

  Scenario: images-S36 Engine off is recognised from the error (Rust)
    Given the list fails with "machine not running" or "Docker unreachable"
    Then the page shows the power tile, "<machine> is stopped", Start and Machines…, and no toolbar buttons
    And a missing machine or a missing Colima show their own screens; any other error shows "Images are not available" with Try Again

  Scenario: images-S37 A host where no image is in use still lists its images (explore test of beta.3, E4)
    Given every image is unused
    Then the "Unused" fold is open at first, so the page is never a lone header, and pressing its header neither folds it nor closes a selected image's detail

  Scenario: images-S38 Pull closes the sheet at once and the pull is a row in the list (Rust, owner round 2)
    Given the Pull Image sheet has a reference that passes its check
    When the person presses Pull
    Then the sheet is gone at once (an empty or malformed reference keeps Pull dimmed and the sheet open, with its words)
    And a row stands above the list: the reference as its name, "Contacting the registry", then "Pulling postgres:16 · 12 of 40 MB" (bytes summed over the layers that said their size) with a thin bar, and a Cancel button
    And the app stays usable: other pages and sheets open, a second pull can start, and the sidebar item Images shows the running count (a small accent number) on every page
    And when the pull ends the row says "Pulled postgres:16" for a few seconds, the page's toast says the same, and the list reads again with the new image in it
    And when the person comes back to Images from another page while it pulls, the row is there

  Scenario: images-S39 A failed pull is a failed row with Retry and Edit… (Rust, owner round 2)
    Given the repository does not exist
    Then the row turns red: "Can't find acme/does-not-exist. Check the name, or sign in with docker login for a private image." and Docker's own text after it (a network failure: "Can't reach the registry for redis. Check your internet connection and try again.")
    And Retry runs the pull again at once; Edit… takes the row away and opens the Pull sheet with the reference as typed; Dismiss takes the row away
    And Cancel on a running row stops the pull and takes the row away

  Scenario: images-S40 Import is a row in the list (Rust, owner round 2)
    When the person presses Import in the path sheet
    Then the sheet is gone at once and a row says "Importing x.tar… 2.1 MB of 4.0 MB" with a bar and Cancel
    And when it ends the row says what Docker loaded ("Imported redis:8") and the list reads again
    And a bad archive turns the row into a failed row with the reason in plain words ("Docker could not load this file: unexpected EOF. Choose an archive made by docker save") and Retry and Dismiss (no Edit…: there is nothing typed to edit; choosing another file is Import again)

  Scenario: images-S41 The window's jobs outlive the page (Rust, owner round 2)
    Given a pull is running and the person opens Containers
    Then the pull is not stopped (the page's effects stop with its view; the jobs are the window's)
    And when Images is built again, the row is in the list, running or done
```

Rust ids added: `images.jobs` (the rows above the list), `images.job.<n>` (the row; its text is "name — words"), `images.job.<n>.cancel|retry|edit|dismiss`; the sidebar's running count is `shell.running.images`. Gone from the Rust sheet: `images-pull-layer-<id>`, `images-pull-close`, `images-pull-retry`, `images-import-done`, `images-import-close`, `images-import-another`. Named states for pictures: `pull-job-running`, `pull-job-failed`, `pull-job-done`, `import-job-running`, `import-job-failed` (they replace `pull-progress`, `pull-done`, `pull-failed`, `import-sending`, `import-done`, `import-failed`).
