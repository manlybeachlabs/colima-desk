# Spec: the About page (D-041, T15)

The About page of the main window, like Calendar Desk's: the app, Colima in plain words, and the maker. Feature `FeatureAbout`
(`AboutFeature`, `AboutPageView`, `AboutWords`); the brand facts and every brand link are in one place, `Brand` / `BrandLinks` in DeskKit
(`Sources/DeskKit/Support/Brand.swift`), shared with the Help menu. Ids `about-S01` to `about-S10`.

```gherkin
Feature: About

  Scenario: about-S01 Where it opens
    When the person presses the sidebar's About row (just above Settings, shell-S50) or the app menu's About Colima Desk
    Then the main window shows the About page (title "About", no toolbar actions); the app menu item brings the window to the front
    And it is not the standard About panel; Command comma still opens Settings

  Scenario: about-S02 The header
    Then the page shows, in one centred column at most 560 pt wide, the app's icon (the brand kit's llama tile, 64 pt), "Colima Desk",
    "Version <x> (<build>) · Free and open source (MIT)" with a "What's new" link (the repo's releases) and a "Copy version info" button
    And then Colima Desk itself (about-S10), then Made by Manly Beach Labs (about-S05, about-S11), and under "About Colima": what Colima is, that Colima Desk is a window on Colima (the machines are the ones `colima list` shows),
    three points (each machine has its own Docker unlike Docker Desktop and OrbStack; no account, licence or subscription; Apple
    Virtualization or Krunkit), then what is installed with its version

  Scenario: about-S03 A missing tool
    Given Colima (or Krunkit) is not installed
    Then its row reads "Not installed", never a made-up version
    And a tool the app does not read (yet) is left out of the table

  Scenario: about-S04 Copy version info
    When the person presses Copy version info
    Then the app's, macOS's and Colima's versions are copied (the first three lines of the Help menu's Copy Diagnostics), with no path
    or name, and the toast says "Copied version info: versions only, no file paths or names."

  Scenario: about-S05 Links
    Then "Colima on GitHub" (github.com/abiosoft/colima), "Colima documentation" (colima.run/docs) and "Lima" (lima-vm.io) open in
    the browser without tags
    And under "Made by Manly Beach Labs": "More free apps for your Mac." with Website, Follow on X and GitHub (the maker's GitHub page)

  Scenario: about-S06 Brand links in one place
    Then every link to Manly Beach Labs or the project is built by `utmURL(base, medium:, campaign:, content:)` with
    utm_source=colima-desk, utm_medium=app, utm_campaign about (this page) or help (the Help menu), utm_content website | x | github | whats_new
    And the tags travel only in a link the person clicks: the app sends nothing by itself
    And a golden list of every brand link guards the convention

  Scenario: about-S07 Words
    Then the words follow the app's voice (plain, short, every sentence ends with a stop) and name no company but Manly Beach Labs
    (Docker Desktop and OrbStack are named as products to compare with, as elsewhere in the app)

  Scenario: about-S08 Look
    Then the page is drawn in light and dark with CastleDesign type (surfaces `about.about`, `about.about-large` at 1280 x 800,
    `about.about-no-colima`, `about.about-loading`, `about.about-copied`, `about.licences-sheet`)
    And the toolbar shows only the sidebar toggle: no machine picker, docker chip or Open in New Window (EV2-12)

  Scenario: about-S09 One About with the Licences (EV2-11)
    Given Settings has no About tab
    When the person presses Licences… under the header (next to Copy version info)
    Then the Licences sheet lists every package of Package.resolved with its licence, Show text opens a row, and Done closes it
    And there is no Check for Updates (the app has no updater)

  Scenario: about-S10 Colima Desk first (owner review 3)
    Then under the header, before About Colima, the page says what the app is, in the landing site's words (colima-desk.github.io):
    "A native Mac app for Colima: your machines, containers, images and Kubernetes in one window, one click away."
    And "Colima Desk is an independent project and is not affiliated with the Colima project, Docker or OrbStack."
    And Website (colima-desk.github.io), Source on GitHub (the repo), MIT Licence (the repo's LICENSE); the maker is named once, by the "Made by Manly Beach Labs" block right under it (about-S11)
    and Report a Problem… (a new issue labelled bug), each tagged with utm campaign about
    And the build number follows the version ("Version 0.2.1 (642)": Scripts/build-app.sh sets CFBundleVersion to the commit count)

  Scenario: about-S11 The maker before About Colima (owner's last notes, T3)
    Then the page reads top to bottom: Colima Desk's header and what the app is, then "Made by Manly Beach Labs" with Website, Follow on X
    and GitHub, then "About Colima" with what is installed and its links (as Calendar Desk's Settings & More ends its own part with the maker)
  Scenario: about-S12 The Linux page (the Rust app)
    Then the page is the same page with these words changed for Linux: "A desktop app for Colima" (not "A native Mac app"), the engines line names QEMU on Linux
    and the copied version info names the Linux release instead of macOS
    And the Installed table lists Colima and the Docker command (read from the selected target's engine); Krunkit is a Mac engine and is not listed
    And the Licences sheet lists the Rust app's packages

  Scenario: about-S13 The version is the one the app was built as (E6)
    Then the version line and Settings' Updates row say the version `Scripts/package-linux.sh --version` built the app as (for example 0.3.0-beta.3)
    And a packaged app's About line names its build after the version, the commit it was made from ("Version 0.3.0 (build f3269c9)":
      the packaging scripts set COLIMA_DESK_BUILD); a plain cargo build shows the version alone, never a made-up number (R07 old-3)
    And the licences sheet is named "Third-Party Notices" (the button "Third-Party Notices…"), beside the MIT Licence link (R07 old-3)
    And the updater compares with the same version
```

## Ids

`page-about` (the page root), `about-version-line`, `about-whats-new`, `about-copy-version`, `about-colima-heading`, `about-colima-lead`,
`about-installed`, `about-tool-<colima|lima|docker|krunkit>`, `about-colima-github`, `about-colima-docs`, `about-lima`, `about-app-icon`, `about-app`, `about-app-lead`, `about-independent`,
`about-app-website`, `about-app-source`, `about-app-licence`, `about-app-report`,
`about-brand-heading`, `about-brand-website`, `about-brand-x`, `about-brand-github`, `about-licences` (then `licences-done`); the sidebar row `sidebar-about`.

## Not yet

- Lima and the docker command rows of the installed table: read when the tool report (D-040) is on the base; until then only Colima
  (`colima version`) and Krunkit (the engine capability, D-039) are listed.
