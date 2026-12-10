# Test cases: Docker stats, files, images, volumes and networks (desk_core::docker: stats, archive, images, volumes, networks)

Issue ENG-004 (`docs/backlog/v0.3/11-engine/README.md` in the ops repo). Swift counterparts: `Tests/DeskEngineTests/StatsParserTests.swift`,
`ArchiveListTests.swift`, `ArchiveReadTests.swift`, `ArchiveTarReaderTests.swift`, `ImagesEngineTests.swift`, `VolumesEngineTests.swift`,
`NetworksEngineTests.swift` and the integration tests next to them.

Test names start with the case id in lower case (`case_<area>_<nn>_…`). They are in `crates/desk_core/tests/docker_resources.rs` (in-process
scripted engines on a real unix socket) and `crates/desk_core/tests/docker_resources_fake.rs` (the Swift package's `fake-dockerd`, busy-20 and
error scenarios; skipped with a message when the binary is not built: `swift build --product fake-dockerd`, or set `FAKE_DOCKERD`;
`DESK_REQUIRE_FAKE_DOCKERD=1` turns a skip into a failure). Docker Hub is always a fake `HubClient`.

Priorities: P0 must pass before merge.

| id | Given · When · Then | prio | test |
|---|---|---|---|
| CASE-STATS-01 | A sample with `precpu_stats` · parsed · CPU is Δcontainer / Δsystem × online CPUs × 100, rounded to two decimals | P0 | `case_stats_01_cpu_from_the_two_readings` |
| CASE-STATS-02 | A first sample with empty `precpu_stats`, then a second · parsed in order · the first gives 0, the second uses the first as its baseline | P0 | `case_stats_02_the_last_sample_is_the_baseline` |
| CASE-STATS-03 | Memory with `total_inactive_file` (v1) or `inactive_file` (v2) · parsed · the cache is taken off the usage | P0 | `case_stats_03_memory_without_cache` |
| CASE-STATS-04 | Several networks and block ops · parsed · rx, tx, read and write are summed; a missing field is 0 | P0 | `case_stats_04_network_and_block_sums` |
| CASE-STATS-05 | A stream cut at any byte · read · one sample per line, in order | P0 | `case_stats_05_samples_split_anywhere` |
| CASE-STATS-06 | A container the engine does not know · stats · `container-not-found`, "No container named or numbered x", with a hint | P0 | `case_stats_06_unknown_container_in_plain_words` |
| CASE-STATS-07 | Two running containers · all · one array per tick, both containers in it | P0 | `case_stats_07_all_gives_one_array_per_tick` |
| CASE-STATS-08 | A stats stream · drop the receiver · the server sees the connection close | P0 | `case_stats_08_dropping_the_stream_closes_the_connection` |
| CASE-STATS-09 | A Docker target · machine usage · `unsupported` (Colima machines have their own) | P1 | `case_stats_09_machine_usage_is_not_a_docker_thing` |
| CASE-STATS-10 | Nothing runs · all · one empty array, then the stream ends | P1 | `case_stats_10_all_with_nothing_running` |
| CASE-TAR-01 | A tar with a file, a folder and a link · read · the entries, kinds, sizes, modes and times | P0 | `case_tar_01_headers_and_content` |
| CASE-TAR-02 | A GNU long name and a pax path · read · the long name wins over the cut one | P0 | `case_tar_02_long_names` |
| CASE-TAR-03 | The same tar fed one byte at a time · read · the same events | P0 | `case_tar_03_split_anywhere` |
| CASE-TAR-04 | The end blocks · read · finished | P1 | `case_tar_04_end_of_archive` |
| CASE-ARCH-01 | A folder tar, depth first · list · only direct children, folders first, names in natural order, full paths, modes like `-rw-r--r--` | P0 | `case_arch_01_list_gives_direct_children` |
| CASE-ARCH-02 | More entries than the scan limit · listing · stops early and says `truncated`; the connection is closed | P0 | `case_arch_02_truncated_listing_says_so` |
| CASE-ARCH-03 | A path that is a link to a folder · listing · asked again with `/.`, the folder's entries | P0 | `case_arch_03_a_link_to_a_folder_is_followed` |
| CASE-ARCH-04 | A path that is a file · listing · one entry, the file itself | P1 | `case_arch_04_listing_a_file_gives_the_file` |
| CASE-ARCH-05 | A big file · read with a limit · the first bytes only, and the connection closes early | P0 | `case_arch_05_read_stops_at_the_limit` |
| CASE-ARCH-06 | A folder · read · `invalid-input`, "is a folder, not a file", hint to list it | P0 | `case_arch_06_reading_a_folder_is_refused` |
| CASE-ARCH-07 | A link to a file (relative) · read · the target's bytes | P0 | `case_arch_07_read_follows_a_link` |
| CASE-ARCH-08 | The engine says it could not find the path · list · "x was not found in the container", hint "Check the path" | P0 | `case_arch_08_missing_path_in_plain_words` |
| CASE-ARCH-09 | The engine says no such container · list · `container-not-found` with the hint | P0 | `case_arch_09_missing_container_in_plain_words` |
| CASE-IMG-01 | Images and containers · list · tags without `<none>`, in-use counts, architecture, newest first | P0 | `case_img_01_list_counts_and_architectures` |
| CASE-IMG-02 | The same image listed twice · list · inspected once (the architecture is kept per image id) | P1 | `case_img_02_architecture_is_asked_once` |
| CASE-IMG-03 | A pull stream cut anywhere, with CRLF lines · pull · progress per layer (current, total), overall lines without a layer, the tag line is not a layer | P0 | `case_img_03_pull_progress_per_layer` |
| CASE-IMG-04 | An error line inside a pull · pull · the stream ends with the engine's words, `image-not-found` with the sign-in hint when the image is missing | P0 | `case_img_04_error_inside_the_pull_stream` |
| CASE-IMG-05 | A pull refused with 404 · pull · `image-not-found` with the sign-in hint | P0 | `case_img_05_refused_pull` |
| CASE-IMG-06 | A bad name · pull · `invalid-input`, "“x” is not a valid image name", an example in the hint | P0 | `case_img_06_invalid_reference` |
| CASE-IMG-07 | 404 and 409 (in use, several tags) · remove · the Images page's words and hints; force changes the hint | P0 | `case_img_07_remove_errors_in_plain_words` |
| CASE-IMG-08 | Dangling only, then all · prune · the `dangling` filter is true, then false; deleted ids and reclaimed bytes come back | P0 | `case_img_08_prune_filters_and_result` |
| CASE-IMG-09 | An image · create and start scratch, remove scratch · created with the helper label, started with a shell and a tty; removed with force | P0 | `case_img_09_scratch_containers` |
| CASE-IMG-10 | An image with no shell · start scratch · "has no shell (/bin/sh)" with the Files tab hint; the container is removed | P0 | `case_img_10_scratch_without_a_shell` |
| CASE-IMG-11 | A table of references · parse · tags, digests, registries with ports, bad names; the pull parameters never have an empty tag | P0 | `case_img_11_reference_grammar` |
| CASE-HUB-01 | A fake Hub · search · ranked: exact name, then official, then stars | P0 | `case_hub_01_search_is_ranked` |
| CASE-HUB-02 | A fake Hub · tags · newest first, linux platforms only, no repeats | P0 | `case_hub_02_tags_keep_linux_platforms` |
| CASE-HUB-03 | The Hub answers 429, 500, junk, or is offline · search · plain errors with hints | P0 | `case_hub_03_hub_failures_in_plain_words` |
| CASE-HUB-04 | A repository of another registry, or 404 · tags · an empty list | P1 | `case_hub_04_other_registries_have_no_tags` |
| CASE-UPL-01 | A file · upload · `Content-Length` of the file, the exact bytes, progress up to the size | P0 | `case_upl_01_upload_sends_the_file_with_progress` |
| CASE-UPL-02 | A `docker save` file · load · progress, then a last message naming the loaded images | P0 | `case_upl_02_load_reports_what_it_made` |
| CASE-UPL-03 | A 200 answer holding an error line · load · the stream ends with "Docker could not load this file" and a hint | P0 | `case_upl_03_load_error_inside_a_200_answer` |
| CASE-UPL-04 | An engine that answers early and closes · upload · its answer is the result, not a broken pipe | P1 | `case_upl_04_early_answer_beats_a_broken_pipe` |
| CASE-UPL-05 | A file that is not there · load · `invalid-input` naming it | P0 | `case_upl_05_missing_file` |
| CASE-VOL-01 | Volumes, `/system/df` and containers · list · sizes, users (sorted, no repeats), labels, sorted by name | P0 | `case_vol_01_list_with_sizes_and_users` |
| CASE-VOL-02 | A name · create · the volume with size 0 | P0 | `case_vol_02_create` |
| CASE-VOL-03 | A volume in use · remove · `in-use` naming the containers, with the hint | P0 | `case_vol_03_remove_in_use_names_the_containers` |
| CASE-VOL-04 | A missing volume · remove · `volume-not-found` with the hint | P0 | `case_vol_04_remove_missing` |
| CASE-VOL-05 | Prune · sent · the `all` filter is true; deleted names and bytes come back | P0 | `case_vol_05_prune_unused_names_too` |
| CASE-VOL-06 | Open and close a helper · open_helper, close_helper · created with the volume at `/volume`, the label, not started; removed with force and without its volumes | P0 | `case_vol_06_helper_container` |
| CASE-VOL-07 | No image on the machine · open_helper · busybox is pulled and used | P1 | `case_vol_07_helper_pulls_busybox_when_needed` |
| CASE-VOL-08 | A tar file · import · volume created, helper created, archive put at `/volume`, helper removed, last message names the volume | P0 | `case_vol_08_import_makes_a_volume` |
| CASE-VOL-09 | The engine refuses the archive · import · "Docker could not unpack this file" with the hint; the volume and the helper are removed | P0 | `case_vol_09_failed_import_cleans_up` |
| CASE-NET-01 | Networks · list · each one inspected (containers, IPv4 subnet first, gateway), natural name order | P0 | `case_net_01_list_inspects_each_network` |
| CASE-NET-02 | A spec with IPv6 and a subnet, and one without · create · the body has `EnableIPv6` always and `IPAM` only with a subnet | P0 | `case_net_02_create_body` |
| CASE-NET-03 | `bridge`, `host`, `none` · remove · refused in plain words without asking the engine to delete | P0 | `case_net_03_built_in_networks_stay` |
| CASE-NET-04 | A network with containers · remove · `in-use`, "in use by a, b, c and 2 more", with the hint | P0 | `case_net_04_remove_in_use_names_the_containers` |
| CASE-NET-05 | Prune · sent · the deleted names come back | P0 | `case_net_05_prune` |
| CASE-NET-06 | A missing network · remove · `network-not-found` with the hint | P0 | `case_net_06_missing_network` |
| CASE-RESFAKE-01 | fake-dockerd busy-20 · stats of one container and of all · samples with memory and CPU; one array per tick | P0 | `case_resfake_01_stats_on_busy_20` |
| CASE-RESFAKE-02 | busy-20 · list files of a container, read a file | P0 | `case_resfake_02_files_on_busy_20` |
| CASE-RESFAKE-03 | busy-20 · list images, pull, prune, load, scratch | P0 | `case_resfake_03_images_on_busy_20` |
| CASE-RESFAKE-04 | busy-20 · list, create, remove, prune volumes; helper; import | P0 | `case_resfake_04_volumes_on_busy_20` |
| CASE-RESFAKE-05 | busy-20 · list, create, remove, prune networks | P0 | `case_resfake_05_networks_on_busy_20` |
| CASE-RESFAKE-06 | fake-dockerd error scenario · every call of every client · fails with the engine's words, never hangs or panics | P0 | `case_resfake_06_error_scenario` |
