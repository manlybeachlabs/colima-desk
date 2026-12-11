# Test cases: every page's title, subtitle and buttons in the window toolbar (job f1-toolbar)

Test names start with the case id (`case_tbr_<nn>_`). The Swift app puts a page's title, its count and its round buttons in the window's toolbar
row; the Rust pages hand them to the shell (`PageEnv::toolbar`, `ToolbarSlots::set_toolbar`, `set_subtitle`) and draw no row of their own.
The compact mode (icons only, then a "…" menu) is `castle_kit::toolbar`; the tests that need no window are in that crate.

| Id | Title | Test name |
|---|---|---|
| CASE-TBR-01 | No page draws its own title row: the title shows once, in `toolbar.title`, and the page's first content starts under the shell's row | `case_tbr_01_the_title_shows_once_in_the_toolbar` |
| CASE-TBR-02 | At 1040x680 every page's toolbar fits: each button and tab inside the row, nothing over another part | `case_tbr_02_the_toolbar_fits_at_1040_by_680` |
| CASE-TBR-03 | At 1280x800 the same, with the selected-item states that add tabs and buttons | `case_tbr_03_the_toolbar_fits_at_1280_by_800` |
| CASE-TBR-04 | In a window narrower than the app's own minimum the buttons fold into icons, then into a "…" menu, and still all fit | `case_tbr_04_a_narrow_window_folds_buttons_into_a_menu` |
| CASE-TBR-05 | The "…" menu opens and a row does what its button did | `case_tbr_05_the_overflow_menu_runs_the_button` |
| CASE-TBR-06 | The count under the title is the page's words (14 running, 12 images · 3.5 GB) | `case_tbr_06_the_subtitle_is_the_pages_count` |
| CASE-TBR-07 | The Logs tab's bar fits the pane at 1040 and its less used buttons are in the "…" menu | `case_tbr_07_the_logs_bar_fits_a_narrow_pane` |
| CASE-TBR-08 | A page sets its subtitle or buttons while it is drawn (its rows just arrived): the shell draws the new words in the next frame, with nothing else asking it to ("Loading" never stays under rows) | `case_tbr_08_the_shell_draws_the_subtitle_a_page_sets_while_it_is_drawn` |