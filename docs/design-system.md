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
