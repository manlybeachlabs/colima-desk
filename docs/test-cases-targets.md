# Test cases: the target chip (SHL-T1, v0.3)

Test names start with the case id; `CASE-TGT-<n>` covers scenario `targets-S<n>` of `docs/spec-targets.md`. Reducer cases: `crates/desk_state/tests/shell.rs`.

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-TGT-01 | targets-S01 | The window opens on default when it answers, else the first target that does | P0 | `case_tgt_01_the_window_opens_on_default_when_it_answers_else_the_first_that_does` |
| CASE-TGT-02 | targets-S02 | A target chosen before stays chosen when the list loads again | P1 | `case_tgt_02_a_target_chosen_before_stays_chosen_when_the_list_loads_again` |
| CASE-TGT-03 | targets-S03 | An unreachable target says why in words | P0 | `case_tgt_03_an_unreachable_target_says_why_in_words` |
| CASE-TGT-04 | targets-S04 | A failing world leaves a state the shell can draw | P1 | `case_tgt_04_the_error_world_leaves_a_state_the_shell_can_draw` |
| CASE-TGT-05 | targets-S05 | A page is available by what the target can do | P0 | `case_tgt_05_a_page_is_available_by_what_the_target_can_do` |
| CASE-TGT-06 | targets-S06 | Page ids round trip | P2 | `case_tgt_06_the_ids_of_pages_round_trip` |
