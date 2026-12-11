# Test cases: Install Colima (owner O2)

Spec: [spec-install-colima.md](spec-install-colima.md). Tests are in `desk_core` (the plan, the probe, the command line of each step: nothing is
ever run), `desk_state` (the reducer on `TcaStore`, over the fake world) and `desk_ui` (the page on the fake world). Names start with the id
(`install_s02_…`). The real install is never run by a test or a flow.

| Id (spec scenario install-Snn) | Title | Priority | Test name |
|---|---|---|---|
| install-S01 | The plan says what is found and shows every command; on a host the title and button name it | P0 | `install_s01_the_apt_plan_says_what_is_found_and_shows_every_command`, `install_s01_on_a_host_the_title_and_button_name_it` |
| install-S02 | Each system gets its own steps (apt, dnf, zypper, pacman, Nix, Homebrew, macOS, RHEL, none) | P0 | `install_s02_each_package_manager_has_its_own_first_step`, `install_s02_arch_with_an_aur_helper_uses_colimas_own_route`, `install_s02_homebrew_on_linux_adds_qemu`, `install_s02_a_mac_without_homebrew_gets_the_route_without_it_and_never_runs_a_downloaded_script`, `install_s02_krunkit_is_added_on_a_mac_that_can_use_it_and_left_out_on_request`, `install_s02_rhel_family_gets_no_automatic_qemu`, `install_s02_no_package_manager_installs_lima_and_colima_only`, `install_s02_the_release_downloads_name_the_files_by_architecture_and_check_their_sums`, `install_s02_versions_compare_as_numbers` |
| install-S03 | An administrator step runs the program with pkexec; a terminal without a polkit agent; the kvm login name is checked | P0 | `install_s03_an_administrator_step_runs_the_program_itself_with_pkexec`, `install_s03_without_a_polkit_agent_the_step_opens_a_terminal`, `install_s03_the_kvm_step_puts_the_login_name_in_the_argument_only_when_it_is_safe` |
| install-S04 | On an SSH host the administrator step is confirmed and named, runs over ssh | P0 | `install_s04_on_a_host_every_step_runs_over_ssh_with_its_commands_on_stdin`, `install_s04_a_port_goes_into_the_ssh_command`, `install_s04_the_alert_names_the_host_and_asks_twice_for_a_prod_host` |
| install-S05 | Progress, failure and retry from the failed step | P0 | `install_s05_a_failed_step_reads_in_plain_words`, `install_s05_a_step_that_fails_stays_failed_and_retry_runs_from_it`, `install_s05_the_steps_tick_one_by_one_and_end_in_done` |
| install-S06 | Success leads to the first machine; kvm and PATH notes | P0 | `install_s06_done_shows_the_version_and_create_a_machine_asks_for_the_sheet`, `install_s06_the_kvm_and_path_notes_come_after_success` |
| install-S07 | Never a downloaded script; too old offers Update in Terminal | P0 | `install_s07_the_app_never_pipes_a_download_into_a_shell`, `install_s07_too_old_names_the_minimum_and_the_command_by_how_it_was_installed` |
| install-S08 | The probe reads the host and only reads | P0 | `install_s08_the_probe_output_becomes_facts`, `install_s08_the_probe_script_only_reads`, `install_s08_a_release_tag_comes_from_the_redirect_url`, `install_s08_a_probe_that_fails_says_why_and_try_again_probes_again` |
| install-S09 | Copy Commands gives exactly what the button runs | P0 | `install_s09_copy_commands_gives_every_step_that_is_not_there_already_with_its_checks`, `install_s09_copy_commands_puts_the_text_on_the_clipboard_and_says_copied_for_two_seconds` |
| install-S10 | Cancel stops after the running step and offers Retry | P1 | `install_s10_cancel_stops_the_running_step_and_offers_retry` |
| install-S11 | Where the page shows (Machines, host notice, other pages open Machines) | P1 | `install_s11_machines_without_colima_shows_the_install_page`, `install_s11_machines_on_a_host_without_colima_shows_the_install_page_for_that_host` |
| install-S12 | First run: the Colima row has Install… | P1 | `install_s12_first_run_without_colima_has_an_install_button_that_opens_the_steps` |
| install-S13 | No sudo at all | P1 | `install_s13_without_any_way_to_be_administrator_the_step_is_for_someone_else` |
| install-S14 | A password in a terminal | P1 | `install_s14_a_password_on_a_host_runs_in_a_terminal_over_ssh` |
| install-S15 | Offline | P1 | `install_s15_offline_runs_nothing_and_says_why` |
| install-S16 | Colima present but something is missing | P1 | `install_s16_only_the_missing_part_is_planned` |
| install-S17 | KVM | P1 | `install_s17_kvm_is_its_own_last_administrator_step` |
| install-S19 | Machines on a cluster | P1 | `install_s19_machines_on_a_cluster_says_it_is_a_cluster` |
| install-S20 | Check Again probes and plans again | P1 | `install_s20_check_again_probes_again_and_plans_again` |
| install-S21 | Nothing runs until the primary button | P0 | `install_s21_nothing_runs_until_the_primary_button` |
| install-S22 | The page's named states draw | P2 | `install_s22_the_install_states_are_named_by_the_machines_page` |

## Flows (channel driver, `Scripts/ui/rs-flows/`)

| Flow | World | What it proves |
|---|---|---|
| `install-apt-run.json` | `no-colima-apt-linux` | The plan page; Tab reaches Install Colima (`expectFocused`); the steps run and the page ends at `Colima 0.10.3 is installed` with Create a Machine… |
| `install-fail-retry.json` | `no-colima-dnf-linux` | A download fails once; the step stays failed, Tab reaches `Retry from Step N` (`expectFocused`), Retry finishes |
| `install-remote-terminal.json` | `no-colima-remote-sudo-linux`, `--target docker/ssh://deploy@nas` | On a host whose sudo asks a password the button says `Install in a Terminal…`; Copy Commands |
| `install-done-create-machine.json` | `no-colima-apt-linux` | After the install, Create a Machine… opens the New Machine sheet |
| `first-run-install.json` | `no-colima-apt-linux`, page `first_run` | The Colima row's Install… (Tab reaches it) opens the steps in place; Back returns to the engines |

Nothing in these flows runs a real installer: the fake world's steps only pretend.
