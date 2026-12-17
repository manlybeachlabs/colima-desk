# Test cases: tooltips on icon-only controls (job f1, fix 6)

Test names start with the case id (`case_tip_<nn>_`). The rule is design-forms-S21 in [spec-design-forms.md](spec-design-forms.md); the Logs
switches are containers-logs-terminal-S20a. The guard counts every icon-only control a page draws that has no tooltip words
(`castle_kit::tooltip::icon_only_without_tip`, on while `audit_icon_only(true)`), so a new icon-only button without `.tip(..)` fails the gate.

The sweep (`crates/desk_ui/tests/tooltips.rs`) draws every page of `PageId::ALL` in its default state, then a shortlist of the states that
add controls (a selected row, each tab, the menus and sheets) over the `busy-20` world; one test, one row per page group so the group a
failure is in reads off the message ("volumes (selected): volumes-copy-mountpoint").

| Id | Page group | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-TIP-01 | Lists: containers, pods, volumes, images, networks | Every icon-only control of the toolbar, the row actions, the group actions and the detail tabs has tooltip words (and its chord where `PageMenuAction::chord()` has one) | P0 | `case_tip_01_every_icon_only_control_of_every_page_has_a_tooltip` |
| CASE-TIP-01 | Machines, connections, fleet, overview, manager | The same for the machine and connection buttons, the star, the copy buttons and the sheets | P0 | `case_tip_01_every_icon_only_control_of_every_page_has_a_tooltip` |
| CASE-TIP-01 | Monitor, commands, settings, about, menu bar, the Software Update window | The same for the fold buttons, the close buttons of notices and banners and the window controls | P1 | `case_tip_01_every_icon_only_control_of_every_page_has_a_tooltip` |
| CASE-TIP-02 | Every source of the kit and of `desk_ui` | A `Button` that draws an icon and no label is written with `.tip(..)`; the lint sees one without | P0 | `case_tip_02_no_icon_only_button_is_written_without_a_tip`, `case_tip_02_the_lint_sees_a_button_without_a_tip` |
| CASE-TIP-03 | The kit | The audit finds an icon-only kit button with no tip and not one with words | P0 | `case_tip_03_the_audit_finds_an_icon_only_button_with_no_tip` |
| CASE-TIP-03 | Logs bar (containers and pods) | Follow, Timestamps, Colours and Wrap are icon switches whose accessible label says the state ("Follow new lines: on"), and the bar has no icon-only control without a tip | P0 | `case_tip_03_the_logs_switches_say_what_they_do_and_whether_they_are_on` |
| CASE-TIP-04 | Real input | A pointer resting on the Open in New Window button and on the Logs Follow switch shows the tooltip, with the words and the chord; pictures in `tmp/snaps-tooltips/` | P1 | `Scripts/ui/rs-flows/tooltips-hover.json` (`castle_xrun`, the `hover` step; needs xdotool and Xvfb; part of the flows run) |
