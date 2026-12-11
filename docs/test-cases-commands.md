# Test cases: Commands (where docker commands go)

Folders: FeatureCommandsTests

The machine-ux cases of the Commands page (spec `docs/spec-shell.md`, shell-S44 and shell-S45). The older Commands cases are in `docs/test-cases-monitor.md`.
Test names start with the case id (`CASE_CMD_<nn>_`).

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-CMD-01 | shell-S44 | docker uses the machine on show: Get started says "In use", no "Use this machine for Docker" item | P0 | `CASE_CMD_01_getStartedInUse` |
| CASE-CMD-02 | shell-S44 | docker goes elsewhere: the sentence names both; Use switches the context | P0 | `CASE_CMD_02_getStartedDiffersAndUse` |
| CASE-CMD-03 | shell-S45 | The machine on show is stopped: the banner says so with Start, which starts it in place | P0 | `CASE_CMD_03_stoppedBannerStarts` |
| CASE-CMD-04 | monitor-S29 | Colima or docker gone (also with no machine picked): first run's tool list; Install with Homebrew, then the page reads again | P0 | `CASE_CMD_04_notInstalledShowsToolList`, flow `commands-no-colima`, surface `commands.not-installed` |
| CASE-CMD-05 | monitor-S28 | The toolbar subtitle after the picker is the machine's state alone; the title sits where Containers' does (1 pt) | P1 | `CASE_CMD_05_toolbarSubtitleAfterPicker`, flow `pages-one-toolbar-row` |
| CASE-CMD-06 | shell-S84 | This computer's own Docker engine lists the Docker group built with its socket ("Talk to Docker on this computer from a terminal."); no Colima or Kubernetes group | P0 | `case_cmd_06_the_computers_own_docker_engine_lists_the_docker_group` |