# Test cases: Images page

Folders: FeatureImagesTests

Case ids are `CASE-IMAGES-nn`; each belongs to the scenario `images-Snn` of `docs/spec-images.md`. Test names start with the case id (`CASE_IMAGES_nn_...`). Snapshot and smoke coverage: `ImagesSurfaces.surfaces` and `Scripts/ui/flows/images.yaml`.

| Id | Scenario | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-IMAGES-01 | images-S01 | The list shows one row per image tag | P0 | `ImagesTests.CASE_IMAGES_01_list_shows_rows` |
| CASE-IMAGES-02 | images-S02 | Dangling image shows as none | P1 | `ImagesTests.CASE_IMAGES_02_dangling_row` |
| CASE-IMAGES-03 | images-S03 | Loading state | P1 | `ImagesTests.CASE_IMAGES_03_loading_state` |
| CASE-IMAGES-04 | images-S04 | No images | P0 | `ImagesTests.CASE_IMAGES_04_empty_state` |
| CASE-IMAGES-05 | images-S05 | Error state and Try again | P0 | `ImagesTests.CASE_IMAGES_05_error_and_retry` |
| CASE-IMAGES-06 | images-S06 | Search narrows the list | P0 | `ImagesTests.CASE_IMAGES_06_search_filters` |
| CASE-IMAGES-07 | images-S07 | Search with no match | P1 | `ImagesTests.CASE_IMAGES_07_search_no_match` |
| CASE-IMAGES-08 | images-S08 | Sort by a column and reverse | P0 | `ImagesTests.CASE_IMAGES_08_sort_toggles` |
| CASE-IMAGES-09 | images-S09 | Select a row shows details | P1 | `ImagesTests.CASE_IMAGES_09_select_shows_details` |
| CASE-IMAGES-10 | images-S10 | Delete an unused image | P0 | `ImagesTests.CASE_IMAGES_10_delete_unused` |
| CASE-IMAGES-11 | images-S11 | Delete blocked while in use | P0 | `ImagesTests.CASE_IMAGES_11_delete_blocked_in_use` |
| CASE-IMAGES-12 | images-S12 | Failed delete says why | P1 | `ImagesTests.CASE_IMAGES_12_delete_failure_toast` |
| CASE-IMAGES-13 | images-S13 | Prune asks first and says what it frees | P0 | `ImagesTests.CASE_IMAGES_13_prune_confirm_preview` |
| CASE-IMAGES-14 | images-S14 | Prune shows space freed | P0 | `ImagesTests.CASE_IMAGES_14_prune_result` |
| CASE-IMAGES-15 | images-S15 | Pull sheet searches Docker Hub through ImagesClient.search and takes any reference | P0 | `ImagesTests.CASE_IMAGES_15_pull_search_and_reference` |
| CASE-IMAGES-16 | images-S16 | Tag picker (ImagesClient.tags) | P1 | `ImagesTests.CASE_IMAGES_16_pull_tag_picker` |
| CASE-IMAGES-17 | images-S17 | Pull progress per layer, list reloads | P0 | `ImagesTests.CASE_IMAGES_17_pull_progress_layers` |
| CASE-IMAGES-18 | images-S18 | Failed pull and retry | P1 | `ImagesTests.CASE_IMAGES_18_pull_failure_retry` |
| CASE-IMAGES-19 | images-S19 | Cancel a pull; machine change reloads | P1 | `ImagesTests.CASE_IMAGES_19_pull_cancel_and_machine_change` |
| CASE-IMAGES-20 | images-S10 | Delete one tag of an image with several | P1 | `ImagesTests.CASE_IMAGES_20_delete_one_tag_of_many` |
| CASE-IMAGES-21 | images-S24 | No machine or a stopped machine asks nothing: the engine-off state; a machine that starts loads quietly | P1 | `ImagesTests.CASE_IMAGES_21_no_machine_or_stopped_machine_shows_the_shared_empty_state` |
| CASE-IMAGES-22 | images-S20 | Every menu item reaches the page | P0 | `ImagesTests.CASE_IMAGES_22_every_menu_command_reaches_the_page` |
| CASE-IMAGES-23 | images-S21 | The machine stops under the open page: no error while Docker refuses, engine-off state once the shell sees the stop (m3-rev-3-01, r4-01) | P0 | `ImagesM4Tests.CASE_IMAGES_23_machine_stops_under_the_open_page` |
| CASE-IMAGES-24 | images-S19 | A burst of Docker events reloads the list once, quietly | P1 | `ImagesM4Tests.CASE_IMAGES_24_events_reload_quietly` |
| CASE-IMAGES-25 | images-S04 | A failing Docker Hub search says "Offline" on the pull sheet (m3-rev-3-02) | P1 | `ImagesM4Tests.CASE_IMAGES_25_pull_search_offline_says_so` |
| CASE-IMAGES-26 | images-S04 | A rate-limited Docker Hub search has its own words | P2 | `ImagesM4Tests.CASE_IMAGES_26_pull_search_rate_limited_words` |
| CASE-IMAGES-27 | images-S01 | An image whose architecture is not known shows none (m3-rev-3-03) | P1 | `ImagesM4Tests.CASE_IMAGES_27_architecture_unknown_is_empty` |
| CASE-IMAGES-28 | images-S03 | Back on the page, an error of the same machine stays on screen while it tries again (no loading flash) | P2 | `ImagesM4Tests.CASE_IMAGES_28_error_stays_shown_while_it_tries_again` |
| CASE-IMAGES-29 | images-S26 | Run… opens New Container on the Containers page with the image | P0 | `ImagesTests.CASE_IMAGES_29_run_opens_new_container_with_the_image` |
| CASE-IMAGES-30 | images-S24 | Start in place from the Images page | P0 | `ImagesTests.CASE_IMAGES_30_start_in_place` |
| CASE-IMAGES-31 | images-S18 | A failed pull says it plainly ("Can't find acme/does-not-exist", the next step), Docker's text under Details; the sheet's buttons say Cancel | P1 | `ImagesM4Tests.CASE_IMAGES_31_pull_failure_says_it_plainly` |
| CASE-IMAGES-32 | images-S27 | The machines cannot be read (`.unavailable`): the page shows that error with Try Again (it reads the machines again), never nothing | P0 | `ImagesEngineUnavailableTests.CASE_IMAGES_32_unavailable_shows_the_machines_error`, smoke `launch-error` |
| CASE-IMAGES-33 | images-S28 | Between Colima running and Docker answering the page keeps the starting state and asks again each second (T12, EV-01) | P0 | `ImagesTests.CASE_IMAGES_33_docker_gap_keeps_the_starting_state`, smoke `images-docker-gap` |
| CASE-IMAGES-34 | images-S29 | An image of another architecture than the machine's carries a badge on its row ("amd64") | P1 | `ImagesTests.CASE_IMAGES_34_architecture_badge`, smoke `images` |
| CASE-IMAGES-35 | images-S30 | Import loads a docker save archive with the bytes sent, names what Docker loaded, reads the list again | P0 | `ImagesTests.CASE_IMAGES_35_import_loads_an_archive`, smoke `images` |
| CASE-IMAGES-36 | images-S30 | A bad archive says so in plain words, with Choose Another File… | P1 | `ImagesTests.CASE_IMAGES_36_import_failure_in_plain_words` |
| CASE-IMAGES-37 | images-S31 | The Terminal tab opens a shell in a temporary container of the image, removed when the tab, row or page closes | P1 | `ImagesTests.CASE_IMAGES_37_terminal_tab_uses_a_temporary_container`, smoke `images` |
| CASE-IMAGES-38 | images-S31 | The Files tab browses a created (never started) container of the image, removed when the tab closes | P1 | `ImagesTests.CASE_IMAGES_38_files_tab_on_a_created_container`, smoke `images` |
| CASE-IMAGES-39 | images-S32 | "Used by" links use the link colour; `accentInk` only on a filled button (source scan) | P1 | `PolishR2Tests.accentInkOnlyOnFilledButtons`, `PolishR2Tests.linkIsNotTheInk`, surface `images.info-used-by` |
| CASE-IMAGES-40 | images-S33 | Unused images under a folded "Unused" header at the end; the choice kept; a search shows the matches (owner's last notes, T2) | P1 | `CASE_IMAGES_40_unusedFolded`, flow `resources-inactive-fold`, surface `images.list` |
| CASE-IMAGES-41 | images-S34 | Import asks for a path and shows progress, then what Docker loaded (Rust) | P1 | `images_s178_import_file_chosen_closes_the_field_and_the_load_is_a_running_row_that_ends_done`, `images_s179_import_of_a_file_that_is_not_an_archive_is_a_failed_row_that_says_why`, flow `resources-images` |
| CASE-IMAGES-42 | images-S35 | Terminal tab shows the placeholder until the kit terminal view lands (Rust) | P2 | surface `images.terminal-tab` |
| CASE-IMAGES-43 | images-S36 | Engine off is recognised from the error code (Rust) | P0 | `images_s24_engine_off_is_recognised_from_the_error`, surface `images.engine-off.stopped` |
| CASE-IMAGES-44 | images-S37 | A host where no image is in use lists its images: the Unused fold is open, and pressing its header does not fold it or close a selected image's detail (explore test of beta.3, E4) | P1 | `case_images_44_a_host_with_nothing_in_use_lists_its_rows` |
| CASE-IMAGES-45 | images-S38 | Pull closes the sheet at once; the pull is a running row with its words and Cancel; the sidebar counts it (Rust, owner round 2) | P0 | `images_s164_pull_tapped_closes_the_sheet_at_once_and_the_pull_is_a_running_row`, `images_s169_the_row_says_how_far_the_pull_is`, flow `images-background` |
| CASE-IMAGES-46 | images-S38 | A finished pull says "Pulled x" (row and toast) and the list reads again; the row is there when the page comes back (Rust) | P0 | `images_s165_a_finished_pull_toasts_and_reads_the_list_again`, `images_s173_a_pull_goes_on_after_the_page_is_gone_and_the_row_is_there_when_it_comes_back`, flow `images-background` |
| CASE-IMAGES-47 | images-S39 | A failed pull is a failed row with Retry, Edit… and Dismiss; Cancel on a running row takes it away (Rust) | P0 | `images_s166_a_pull_that_fails_is_a_failed_row_with_retry_edit_and_dismiss`, `images_s167_a_pull_that_cannot_reach_the_registry_says_so`, `images_s168_cancel_on_a_running_row_stops_the_pull_and_takes_the_row_away` |
| CASE-IMAGES-48 | images-S40 | Import is a row; a bad archive is a failed row with Retry and Dismiss, no Edit… (Rust) | P1 | `images_s178_import_file_chosen_closes_the_field_and_the_load_is_a_running_row_that_ends_done`, `images_s179_import_of_a_file_that_is_not_an_archive_is_a_failed_row_that_says_why` |
