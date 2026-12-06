# Design system

The `CastleDesign` target (`Sources/CastleDesign`) holds every shared look of the app: colours, type, spacing, buttons, rows, tabs, page frame, empty state, toast. Feature views use these and write no colour, font size or radius of their own.

Put `PaletteRoot { … }` once at the root of a window, sheet or render. Read colours with `@Environment(\.palette)`. `DesignGallery` (`Gallery/DesignGallery.swift`) draws every component in every state; `DesignGallery.surfaces` lists its pictures for the snapshot tool.

The accent is one token, `Brand` in `Theme.swift` (`#1FA88A` light, `#3CC4A4` dark). The prominent fill, the link colour and the soft wash are derived from it so contrast holds (4.5 to 1; 7 to 1 under Increase Contrast).

| Component | File | What it is for |
|---|---|---|
| `Palette`, `PaletteRoot`, `Brand`, `Tone` | `Theme.swift` | Colour tokens in light, dark, Reduce Transparency and Increase Contrast; the accent token |
| `CastleScale`, `CastleRadius`, `CastleSpace`, `.castle()` fonts | `CastleScale.swift` | Six text sizes, radii, spacing steps, control heights; `Font.castle(.body, .medium)` |
| `CastleButtonStyle` (`.castle(.primary / .secondary / .plain / .destructive / .destructiveSolid, size:)`) | `Components.swift` | Capsule buttons, round glass actions |
| `IconLabel` | `Components.swift` | An SF Symbol in front of a title |
| `StatusDot`, `Badge` | `Components.swift` | A small state dot; a small capsule label |
| `StatusShape`, `StatusShapeView`, `StatusView`, `StatusMetrics` | `Components.swift` | State shape (dot, bars, ring, turning arc, diamond, triangle) plus the state word |
| `Meter`, `IndeterminateMeter` | `Components.swift` | Progress bar with a known or unknown amount |
| `CardBackground`, `FormGroup`, `FormRow` | `Components.swift` | Flat card, grouped list with a small title, label/detail/trailing row |
| `SegmentedChoice` | `Components.swift` | Two or three way choice (Cable / Wi-Fi) |
| `CastleField` | `Components.swift` | Filled text field |
| `NoticeBox` | `Components.swift` | A tinted notice, one action at most |
| `SidebarRow`, `SidebarBadge`, `HideSidebarButton` | `Navigation.swift` | Sidebar row (symbol, title, count), the count capsule, the round glass hide-sidebar button |
| `SectionHeader` | `Navigation.swift` | Small list section label with a count and an optional fold toggle |
| `ListRow` | `Navigation.swift` | List row: symbol tile, name, one line under it, trailing view; selected, hover, warning line |
| `CastleTabBar` | `Navigation.swift` | Pill tab bar for a detail page (Info, Stats, Logs, Terminal, Files) |
| `PageFrame`, `PageTitleRow`, `QuietNote`, `RowsCard` | `Page.swift` | Page title and subtitle ("Containers · 5 running") with trailing toolbar buttons over a scrolling body |
| `EmptyListView`, `EmptyList` | `Page.swift` | Empty list page: title, one sentence, optional filled button |
| `.toast(_:)`, `ToastOverlay` | `Page.swift` | One-line toast at the foot of a view |
| `CopyButton`, `CopyConfirmation` | `CopyButton.swift` | Button that copies and says "Copied" for three seconds |
| `CastleScroll` | `Theme.swift` | Scroll view that is a plain stack in an offscreen render |
| `PlainSize`, `Sentences` | `Figures/` | One formatter for sizes, speeds and counts (dot decimals on every Mac); sentence joining |
| `LabelledField`, `ValidationMessage` | `Forms/FormRows.swift` | Field with label, help line and validation message; one-sentence problem (orange) or hint (grey) |
| `FormControlRow`, `StepperRow`, `SliderRow`, `ToggleRow`, `CastleSwitch`, `ChoiceRow`, `PathPickerRow` | `Forms/FormRows.swift` | Term + help at the left, control at the right; every row takes `id` (`<page>-<control>`) |
| `FormMath` | `Forms/FormMath.swift` | Step, snap and path-shortening rules as pure functions |
| `ConfirmDialog`, `ConfirmCheckbox`, `.confirmOverlay(isPresented:)` | `Feedback/ConfirmDialog.swift` | Confirm dialog; `isDestructive` makes the button red; optional checkbox |
| `ErrorScreen`, `NotInstalledScreen` | `Feedback/ErrorScreens.swift` | Full-page error with Details and Copy; Colima-not-installed with the install command |
| `AboutView`, `AboutModel`, `AboutActions` | `Windows/AboutViews.swift` | The About window (420 pt) |
| `LicensesSheetView`, `LicensesSheetModel`, `SheetSurface` | `Windows/` | Licences sheet with Show text per row; the sheet frame |
| `DesignGallery` | `Gallery/DesignGallery.swift` | Every component in every state, for review and snapshots |

Environment keys: `palette`, `isStaticRender` (true in an offscreen render, where AppKit-backed controls draw plain equivalents), `accessibilityForce`, `popoverHosted`.

## Shared pieces of the machines and containers UX

Built once, used by every page; the words live inside the components so every page says the same thing.

- **Engine state** (`DeskKit/Support/EngineState.swift`, `@Shared(.engineState)`): `unknown` until the shell's first machines read (pages show nothing then: no Loading, no "No machine running"), then `noColima`, `noMachine`, `stopped(machine, otherRunning)`, `starting`, `creating`, `startFailed` (with an `OperationProgress`) or `running`. The shell is the only writer (`EngineState.derive` from the machines, the picked machine and the operations).
- **Docker target** (`DockerTarget`, `@Shared(.dockerTarget)`): where docker commands in Terminal go. Never print a raw context name: `DockerTargetWords` says `colima` → "default", `colima-work` → "work", `desktop-linux` → "Docker Desktop", `orbstack` → "OrbStack", `default` → "another Docker app (not Colima)".
- **Operation progress** (`DeskOperation.steps`, `OperationProgress`, `MachineStep`): the steps of a create or start (download, machine, Docker, Kubernetes, docker commands), the current one, Colima's latest line and the time so far ("step 2 of 4 · 0:50", "Starting Docker… 0:42").
- **Quiet reloads** (`ResourcePhase`): only a machine change from nothing shows Loading, and only after 300 ms; an events reload, a recheck or an appear keeps what is shown; Docker unreachable while the machine is not running, or within 10 s of the first such failure, is not an error.
- **EngineOffView**: icon tile (44 pt), title, one line, one main button and a link, centred in the page. Stopped: "default is stopped" · "Docker runs inside this machine. Start it to see your containers." · [Start default] · Machines…; starting and creating keep the same layout with the step line and no buttons; failed: "default didn't start" · Colima's message · [Try Again]; no machine: "No Colima machine yet" · [Create Default Machine] Customize…; not installed: "Colima is not installed" · `brew install colima` · [Check Again]. AX ids `<page>-engine-off`, `<page>-engine-starting`, `<page>-engine-off-start`, `-create`, `-customize`, `-machines`, `-show-other`, `-check`.
- **StepProgressView** and **StepProgressLine**: a mark per step (circle, spinner, check, cross), the current step in semibold, each step's time, an optional bar, "Colima: <line>" and the total. AX ids `<prefix>-step-<n>` (value: the status) with a marker `<prefix>-step-<n>-<status>`, `<prefix>-line`, `<prefix>-elapsed`, `<prefix>-fraction`.
- **Sheets** (`SheetSurface`, docs/contracts/sheets.md): 470 wide (a sheet with a results list may be wider), a 15 pt semibold title, an optional grey message, inset 20, the foot with a ? on the left and the buttons on the right; regular buttons in the foot are 24 pt high. In dark the sheet is raised (#2A2B30) with a hairline edge. Cards inside: `FormCard` with `SheetFormRow` (label left, 38 pt; 36 for a switch).
- **Empty lists**: `EmptyListView(symbol:title:line:primary:secondary:id:)`, a symbol tile above the title.
- **Words**: `ProgressWord.loading("containers")` → "Loading containers…", `ProgressWord.busy(.starting, "default")` → "Starting default…" (never "Working…"); `Sentences.cannotUndo(consequence:)` → "Its data is deleted. This can't be undone."
- **Recommended default machine** (`MachineConfig.recommended`, `DefaultMachine.create`): Colima's defaults (2 CPUs, 100 GB disk, vz, virtiofs, Docker) with 4 GB memory on a Mac with 16 GB or more, else 2 GB; made docker's target, as it is the first machine (D-037).
- **Settings**: `DeskSettings.startDefaultMachineOnOpen`, on by default (also for settings saved by an older version).
- **Routes**: Machines `new?name=<n>` opens the New Machine sheet with the name (the first machine activates); Containers `new` and `new?image=<ref>` open New Container on the picked machine.
- Pictures: `design.engine-off.{stopped,starting,none,no-colima,failed}`, `design.step-progress.{running,failed,download}`, `design.sheet-surface`.
