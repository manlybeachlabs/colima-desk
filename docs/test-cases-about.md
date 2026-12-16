# Test cases: the About page (D-041, T15)

Folders: FeatureAboutTests

Test names start with the case id (`CASE_ABOUT_<nn>_`); `CASE-ABOUT-<n>` covers spec scenario `about-S<n>` in `docs/spec-about.md`. Reducer
tests use `TestStore`; the look is covered by the `about.*` snapshot surfaces (light and dark) and the live flows `about` and `about-menu`.

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-ABOUT-01 | about-S01 | The sidebar row and the app menu's About Colima Desk show the page in the main window | P1 | `RootFeatureTests.CASE_ROOT_47_aboutMenuOpensThePage`, flows `about`, `about-menu` |
| CASE-ABOUT-02 | about-S02 | The versions load once: app, macOS, Colima, Krunkit; the version line | P1 | `CASE_ABOUT_02_versionsLoaded`, surface `about.about`, flow `about` |
| CASE-ABOUT-03 | about-S03 | A missing tool reads "Not installed"; an unread one is left out | P1 | `CASE_ABOUT_03_missingTool`, surface `about.about-no-colima` |
| CASE-ABOUT-04 | about-S04 | Copy version info copies three version lines and toasts | P2 | `CASE_ABOUT_04_copyVersionInfo`, surface `about.about-copied`, flow `about` |
| CASE-ABOUT-05 | about-S05 | Each link opens its page: brand links tagged, Colima's and Lima's not | P1 | `CASE_ABOUT_05_linksOpen` |
| CASE-ABOUT-06 | about-S06 | Every brand link, golden; Help menu links share it | P0 | `CASE_ABOUT_06_brandLinksGolden` |
| CASE-ABOUT-07 | about-S07 | The words | P2 | `CASE_ABOUT_07_words` |
| CASE-ABOUT-08 | about-S08 | The surfaces, light and dark; no picker or docker chip in the toolbar | P2 | `CASE_ABOUT_08_surfaces`, flow `about` (`expect_absent: shell-machine-picker`) |
| CASE-ABOUT-09 | about-S09 | One About: Licences under the header, every package listed (EV2-11) | P1 | `CASE_ABOUT_09_licences`, `CASE_ABOUT_09_licencesListEveryPackage`, surface `about.licences-sheet`, flow `about` |
| CASE-ABOUT-10 | about-S10 | Colima Desk first: the brand kit's icon, version and build, what the app is, independent, made by Manly Beach Labs, Website, Source on GitHub, MIT Licence, Report a Problem… (owner review 3 and 6, T6, T8) | P1 | `CASE_ABOUT_10_appFirstWithTheBrandIcon`, `CASE_ABOUT_05_linksOpen`, `CASE_ABOUT_07_words`, surface `about.about`, flow `about` |
| CASE-ABOUT-11 | about-S11 | The order: Colima Desk's header, then Made by Manly Beach Labs (Website, X, GitHub), then About Colima with the installed versions (owner's last notes, T3) | P1 | flow `about` (`expect_below`), surfaces `about.about`, `about.about-large` |
| CASE-ABOUT-12 | about-S12 | The Linux words, the installed table without Krunkit, the Rust licences | P2 | `case_about_12_linux_words` |
| CASE-ABOUT-13 | about-S13 | The version line is the version the app was built as (the packaging script's `--version`, for example 0.3.0-beta.3), then the packaged build (the commit, R07 old-3), never a made-up number (E6) | P1 | `case_about_13_the_app_version_is_the_packaged_one`, `case_about_13_the_build_follows_the_version` |