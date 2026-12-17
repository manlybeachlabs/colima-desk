# Spec: design forms, dialogs and windows (DS-T2)

Shared form rows, validation message, confirm dialog, error and not-installed screens, About window and Licences sheet in `CastleDesign`. Ids `design-forms-S01` to `S19`.

```gherkin
Feature: Form rows

  Scenario: design-forms-S01 A labelled field shows its label, help line and value
    Given a field "Name" with the help line "Letters, digits and dashes"
    When the person types "dev"
    Then the field holds "dev" and the label and help stay above and below it

  Scenario: design-forms-S02 A field with a problem shows the validation message
    Given a field whose value is not allowed
    Then a message in plain words shows under the field and VoiceOver reads it with the field

  Scenario: design-forms-S03 A stepper changes by one step inside its limits
    Given a stepper "CPUs" at 2 with limits 1 to 8
    When the person presses plus
    Then it shows 3
    And at 8 plus is dimmed, and at 1 minus is dimmed

  Scenario: design-forms-S04 A slider shows its value in words
    Given a slider "Memory" from 1 to 16 GB at 4 GB
    When the person drags it or presses the arrow keys
    Then the value text changes in whole steps and never leaves the range

  Scenario: design-forms-S05 A toggle row switches and keeps its help line
    Given a toggle row "Kubernetes" that is off
    When the person presses it
    Then it is on and VoiceOver says "on"

  Scenario: design-forms-S06 A segmented choice picks one of two or three
    Given a choice "Runtime" with Docker, Containerd
    When the person picks Containerd
    Then only Containerd is selected

  Scenario: design-forms-S07 A path picker shows the folder, middle shortened
    Given a path picker with a very long folder
    Then the end of the path shows and the middle is cut
    And an empty path shows the placeholder
    And Choose… asks for a folder

  Scenario: design-forms-S08 Rows can be disabled
    Given a locked form
    Then every row is dimmed and ignores presses

Feature: Dialogs and screens

  Scenario: design-forms-S09 A confirm dialog asks once
    Given a confirm dialog "Stop machine?"
    When the person presses Stop
    Then the confirm action runs once and Cancel does not run it

  Scenario: design-forms-S10 A destructive confirm says what is lost, in red
    Given a confirm dialog "Delete machine?" with the destructive style
    Then the confirm button is red and Cancel is the default for Return

  Scenario: design-forms-S11 A confirm dialog may carry a checkbox
    Given a confirm dialog with the checkbox "Also delete its disk"
    When the person ticks it and confirms
    Then the confirm action reports the box as ticked

  Scenario: design-forms-S12 Escape cancels a confirm dialog
    Given a confirm dialog is open
    When the person presses Escape
    Then it closes without running the confirm action

  Scenario: design-forms-S13 The error screen says what, offers one action and hides the cause
    Given an error screen "Can't reach Colima"
    Then one sentence and one main button show
    And Details opens the technical text, and it can be copied

  Scenario: design-forms-S14 The not-installed screen shows the install command
    Given Colima is not installed
    Then the screen says so, shows the command "brew install colima", Copy and Check again

  Scenario: design-forms-S15 Long text on screens wraps and never overflows
    Given a very long title and cause
    Then both wrap and every button stays whole

Feature: Windows

  Scenario: design-forms-S16 The About window shows name, version and links
    Given version 0.1.0 build 12
    Then it shows the icon, name, tagline, "Version 0.1.0 (build 12)", Check for Updates, Licences and the links

  Scenario: design-forms-S17 About buttons run their actions and Escape closes
    When the person presses Licences or Escape
    Then the licences action or close action runs once

  Scenario: design-forms-S18 The Licences sheet lists every part with its licence
    Given 6 parts
    Then each row shows name, licence and Show text, and Done closes the sheet

  Scenario: design-forms-S19 A licence row opens its text
    When the person presses Show text on a row
    Then the licence text shows under it and Hide text folds it

  Scenario: design-forms-S20 A segmented choice can name each side
    Given a segmented choice (or ChoiceRow) given one id per side
    Then each side carries its id (Settings > Appearance: `settings-appearance-system`, `-light`, `-dark`); without ids nothing changes

  Scenario: design-forms-S21 Icon-only controls
    Given a control that shows only an icon (a toolbar button, a round row action, a Logs switch, a copy, close or fold button), on any
      page, sheet or window
    When the pointer rests on it for the usual delay
    Then castle_kit's tooltip shows the action in plain words ("Follow new lines", "Delete container…", "Copy mount point"), with the
      shortcut after it when the action has one ("Open in New Window  Ctrl+I")
    And a control that is a switch says its state in the same words and in its accessible label ("Follow new lines: on")
    And the kit's buttons take the words as `.tip(..)` (`Button`, `icon_button`, `toolbar_icon_button`, a toolbar `Icon` item, a table
      `RowAction` all do; any other element takes `TipExt::tip`), and a control drawn with an icon and no words and no tip fails the gate:
      the audit over every page (`desk_ui/tests/tooltips.rs`) and the lint over the sources of the kit and of `desk_ui`
```
