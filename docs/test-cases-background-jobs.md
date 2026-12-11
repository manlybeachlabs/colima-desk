# Test cases: background jobs (work that runs in the list, not in the sheet)

Spec: [rust-page-contract.md](rust-page-contract.md) "Work that takes time" and `crates/desk_state/src/jobs.rs`. The per-sheet cases are in each page's
test-cases file (containers-new-S04..S12 and S31..S34, images, volumes, networks, machines).

| Id | Title | Priority | Test name |
|---|---|---|---|
| jobs-S01 | A started job is a running row with its first words | P0 | `jobs_s01_a_started_job_is_a_running_row_with_its_first_words` |
| jobs-S02 | Pull bytes are summed over the layers, then Creating…, Starting…, Done | P0 | `jobs_s02_pull_bytes_are_summed_over_the_layers_then_creating_then_starting` |
| jobs-S03 | A failure says why and offers Retry and Edit… | P0 | `jobs_s03_a_failure_says_why_and_offers_retry_and_edit` |
| jobs-S04 | A name in use and a start that failed have their own words | P1 | `jobs_s04_a_name_in_use_and_a_start_that_failed_have_their_own_words` |
| jobs-S05 | Cancel takes a running row away; Dismiss only a finished one | P0 | `jobs_s05_cancel_takes_a_running_row_away_and_dismiss_only_a_finished_one` |
| jobs-S06 | Each page counts its own running jobs (the sidebar count) | P1 | `jobs_s06_each_page_counts_its_own_running_jobs` |
| jobs-S07 | The work of each kind runs against the engine and ends done | P0 | `jobs_s07_the_work_of_each_kind_runs_against_the_engine_and_ends_done` |
| jobs-S08 | A finished row leaves after a few seconds | P2 | `jobs_s08_a_finished_row_leaves_after_a_few_seconds` |
| jobs-S09 | A watcher hears every change until it is dropped | P2 | `jobs_s09_a_watcher_hears_every_change_until_it_is_dropped` |
