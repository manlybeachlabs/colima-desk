# Test cases: first run opens on what runs (job fr1-first-run)

The first run never asks which engine to use. A running engine opens the app on its Containers; when nothing runs, one page has a main action
that does the useful thing, and every button on it does something the owner can see. Reducer cases use `TcaStore`; view cases draw the page in GPUI's test window.

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-FR1-01 | Names say what an engine is | P1 | `case_fr1_01_names_say_what_an_engine_is` |
| CASE-FR1-02 | The system socket says what it points to | P1 | `case_fr1_02_the_system_socket_says_what_it_points_to` |
| CASE-FR1-03 | Sockets are classified | P1 | `case_fr1_03_sockets_are_classified` |
| CASE-FR1-04 | A stopped engine has a hint and no dead button | P1 | `case_fr1_04_a_stopped_engine_has_a_hint_and_no_dead_button` |
| CASE-FR1-05 | Four docker sockets one runs the app opens on it | P1 | `case_fr1_05_four_docker_sockets_one_runs_the_app_opens_on_it` |
| CASE-FR1-06 | Linux flow over several docker contexts | P1 | `case_fr1_06_linux_flow_over_several_docker_contexts` |
| CASE-FR1-07 | A mac world is a mac | P1 | `case_fr1_07_a_mac_world_is_a_mac` |
| CASE-FR1-08 | The pick prefers colima then the current context | P1 | `case_fr1_08_the_pick_prefers_colima_then_the_current_context` |
| CASE-FR1-09 | Nothing runs the page stays and nothing opens | P1 | `case_fr1_09_nothing_runs_the_page_stays_and_nothing_opens` |
| CASE-FR1-10 | Primary by state | P1 | `case_fr1_10_primary_by_state` |
| CASE-FR1-11 | Install label | P1 | `case_fr1_11_install_label` |
| CASE-FR1-12 | Button start default starts and opens | P1 | `case_fr1_12_button_start_default_starts_and_opens` |
| CASE-FR1-13 | Button create default creates and opens | P1 | `case_fr1_13_button_create_default_creates_and_opens` |
| CASE-FR1-14 | Create default failure says why and the button comes back | P1 | `case_fr1_14_create_default_failure_says_why_and_the_button_comes_back` |
| CASE-FR1-15 | Button install opens the steps and back reads again | P1 | `case_fr1_15_button_install_opens_the_steps_and_back_reads_again` |
| CASE-FR1-16 | Button check again looks again | P1 | `case_fr1_16_button_check_again_looks_again` |
| CASE-FR1-17 | Button skip leaves the page | P1 | `case_fr1_17_button_skip_leaves_the_page` |
| CASE-FR1-18 | Button add a remote host opens connections | P1 | `case_fr1_18_button_add_a_remote_host_opens_connections` |
| CASE-FR1-19 | Button customize opens machines | P1 | `case_fr1_19_button_customize_opens_machines` |
| CASE-FR1-20 | Button use colima switches the context and says so | P1 | `case_fr1_20_button_use_colima_switches_the_context_and_says_so` |
| CASE-FR1-21 | A failed save is a message not a dead click | P1 | `case_fr1_21_a_failed_save_is_a_message_not_a_dead_click` |
| CASE-FR1-22 | Swift words of the steps | P1 | `case_fr1_22_swift_words_of_the_steps` |
| CASE-FR1-23 | A jump before the targets are read is kept and chosen when they are | P1 | `case_fr1_23_a_jump_before_the_targets_are_read_is_kept_and_chosen_when_they_are` |
| CASE-FR1-24 | Two rows with one name have two element ids | P1 | `case_fr1_24_two_rows_with_one_name_have_two_element_ids` |
| CASE-FR1-25 | Kiri runs the app opens on it without a question | P1 | `case_fr1_25_kiri_runs_the_app_opens_on_it_without_a_question` |
| CASE-FR1-26 | Nothing runs the page says what to do | P1 | `case_fr1_26_nothing_runs_the_page_says_what_to_do` |
| CASE-FR1-27 | Button start default opens the app on the machine | P1 | `case_fr1_27_button_start_default_opens_the_app_on_the_machine` |
| CASE-FR1-28 | Button skip leaves the page | P1 | `case_fr1_28_button_skip_leaves_the_page` |
| CASE-FR1-29 | Button add a remote host opens connections | P1 | `case_fr1_29_button_add_a_remote_host_opens_connections` |
| CASE-FR1-30 | Button check again reads again | P1 | `case_fr1_30_button_check_again_reads_again` |
| CASE-FR1-31 | Button create default opens the app on the new machine | P1 | `case_fr1_31_button_create_default_opens_the_app_on_the_new_machine` |
| CASE-FR1-32 | Button customize opens machines | P1 | `case_fr1_32_button_customize_opens_machines` |
| CASE-FR1-33 | Button install with homebrew opens the steps | P1 | `case_fr1_33_button_install_with_homebrew_opens_the_steps` |
| CASE-FR1-34 | Linux lists the engines and starts the machine | P1 | `case_fr1_34_linux_lists_the_engines_and_starts_the_machine` |
| CASE-FR1-35 | Linux kiri runs the app opens on it | P1 | `case_fr1_35_linux_kiri_runs_the_app_opens_on_it` |
| CASE-FR1-36 | A message shows on the page | P1 | `case_fr1_36_a_message_shows_on_the_page` |
| CASE-FR1-37 | Button use colima says what happened | P1 | `case_fr1_37_button_use_colima_says_what_happened` |
| CASE-FR1-38 | All ready shows the steps done and get started waiting | P1 | `case_fr1_38_all_ready_shows_the_steps_done_and_get_started_waiting` |

## Flows (channel driver, `Scripts/ui/rs-flows/`)

| Flow | What it shows |
|---|---|
| `first-run-kiri.json` | Kiri runs: the app opens on Containers with no question (world `engines-kiri`) |
| `first-run-linux-kiri.json` | The same on a Linux computer (world `engines-kiri-linux`) |
| `first-run-start-default.json` | Nothing runs: Start default opens the app |
| `first-run-skip.json` | Skip for Now leaves the page |
| `general-first-run.json`, `shell-keys-first-run.json` | The page and its keys over `engines-stopped` |
| `first-run-install.json` | Install with Homebrew steps (unchanged) |

Other proofs: `crates/desk_fakes/tests/colima_tool.rs` (`case_fkc_12`, the extra contexts), `apps/colima_desk/tests/live_e2e.rs` (`case_wire_91`, `case_wire_93`, the real window over the fake binaries), `apps/colima_desk/src/live/system.rs` (`case_fr1_a_dangling_link_still_says_where_it_points`).
