# mac5: the Swift app's exact SF Symbols on the Mac

Owner round 3, item 4: "for icons, can we use exact icon set from old swift version to rust? that one is better".

## 1. What was built

**Licence first.** SF Symbols may be used only in apps for Apple platforms and may not be copied into a bundle. So nothing of them is in this repo or in the
app: on the Mac the app asks macOS for each symbol at run time (`NSImage(systemSymbolName:)`), draws it into a bitmap at the window's pixel scale and keeps
the bitmap in memory. Linux may not ship SF Symbols and keeps Lucide. A headless picture, or a Mac with `COLIMA_DESK_SYMBOLS=0`, also keeps Lucide.

| Part | Where | What |
|---|---|---|
| Kit: icon id, provider, cache | `crates/castle_kit/src/icon.rs`, `symbols.rs`, `symbol_map.rs` | `icon(id, box, colour)` returns `IconEl`. An icon id names both drawings: its Lucide SVG and, in `symbol_map.rs`, its SF Symbol name. With a provider installed (`symbols::install`) the icon is the symbol; without one it is the Lucide SVG, drawn exactly as before. A call site says the Swift view's font: `.point(13.0)`, `.weight(Weight::Medium)`, `.hierarchical()`, `.palette(c)`, `.rotate(deg)`, `.symbol("name")`, `.image_scale(..)`; an id may carry the symbol after a colon (`"trash:trash.slash"`: Lucide id, then SF Symbol). The layout box stays the Rust box; the bitmap is as big as the symbol needs and is centred on the box, so layout does not move. Bitmaps are cached by (symbol, point, weight, scale, mode, colours, pixel scale, rotation); a new appearance is a new colour and a new window scale a new key, so both redraw. |
| Mac renderer | `crates/desk_platform/src/symbols.rs`, `mac/symbols.rs` (objc2, no new crate) | `NSImage(systemSymbolName:)` + `NSImageSymbolConfiguration` (point size, weight, scale; hierarchical or palette colours) drawn into an `NSBitmapImageRep`; monochrome symbols are drawn as templates and tinted with source-in, so a knocked-out check stays knocked out as in SwiftUI. Centred on the symbol's alignment rectangle (the text line), so symbols sit on the baseline of their label. Elsewhere `available()` is false. |
| App glue | `apps/colima_desk/src/symbols.rs` | installs the provider at start and in `--shoot`; nothing on Linux. |
| Tests | `apps/colima_desk/tests/symbols_exist.rs`, `castle_kit` `symbol_map` tests | every mapped or colon-named symbol exists on the system that draws it (a typo would keep Lucide silently); every icon id without a symbol is named with its reason. |
| Speed | `apps/colima_desk/examples/symbol_pacing.rs` | see section 5. |

Picture tool changes outside the icon code (small, for the pairs): `apps/colima_desk` `--shoot` draws the tray panel with `COLIMA_DESK_SHOOT_PANEL=1` and fills the
`panel` field of the picture spec that the base left out (`--features pictures` did not compile on the base); `castle_render` holds the mouse down at
`COLIMA_DESK_SHOOT_PRESS=x,y` (points) for a pressed-button picture.

## 2. Inventory

"Rust icon before" is the Lucide id (or the kit default) and box; "after" is the SF Symbol, point size and weight the Swift view uses, read from its source.
Where Swift draws no symbol, the row says so and the Rust icon is left as it was (Lucide on both systems) or keeps its id's default symbol.

### 2a. Kit components (`crates/castle_kit`)

| Place | Swift (file:line, symbol, point, weight, colour) | Rust before | Rust after |
|---|---|---|---|
| Toolbar icon buttons (every page) | `PageToolbar.swift:370` `ToolbarIconButtonStyle`: 15 regular, text | `toolbar_button.rs` Lucide, box 16 | symbol of the id, 15 regular |
| Sidebar toggle | `Navigation.swift:66` `sidebar.leading` 13 regular | `panel-left`, box 16 | `sidebar.leading`, 13 regular |
| Toolbar label capsule | `Components.swift:173` `IconLabel` 13 medium | Lucide, box 11 | 13 medium |
| Buttons with a glyph (`Button::glyph`, trailing) | `Components.swift:96,126-135` body medium (semibold on big sizes) | Lucide, box 13 | 13 medium (semibold Large) |
| Row actions (list/foot icon buttons) | `OutlineRow.swift:310` 12 medium | Lucide, box 14 | 12 medium |
| Round send arrow, attach | `arrow.up` 12 semibold; `paperclip` 12 medium | `arrow-up-bold`, `paperclip` | same symbols, 12 semibold / 12 medium |
| Pills | caption semibold | Lucide, box 10 | 10 semibold |
| Banner marks, inline notices | Swift marks: `exclamationmark.triangle.fill`, `xmark.circle.fill` (`ToolChecklistView.swift:191`, `FormRows.swift:40`) | `triangle-alert-fill`, `octagon-x-fill`, boxes 14 / 12 | `exclamationmark.triangle.fill`, `xmark.circle.fill`; 13 and 11 |
| Search field mark | `ImagesView.swift:183` `magnifyingglass` body regular | `search`, box 11 | 13 regular |
| Validation mark | `FormRows.swift:40` caption | `triangle-alert-fill`, box 11 | 11 |
| Stepper, picker chevron | `FormRows.swift:79` 13 semibold; sheets' pickers caption regular | `plus`/`minus`, `chevrons-up-down` | 13 semibold; `chevron.up.chevron.down` 11 |
| Segmented tabs | `Navigation.swift:186` caption medium | Lucide, box 13 | 11 medium |
| Menu rows | native menus: 13 regular; check `checkmark` caption semibold (`ShellView.swift:494`) | Lucide boxes 11/12 | 13 regular; check 11 semibold |
| Checkbox tick | system checkbox | `check-bold` | `checkmark` bold 9 |
| Empty state | `Page.swift:130` 20 medium | Lucide, box 20 | 20 medium |
| Table sort chevron, group chevron | `MonitorView.swift:150` 9 bold; `:246` 11 semibold | `chevron-up/down/right`, box 9 | same symbols, 9 bold / 11 semibold |
| Disclosure chevrons (rotating) | `Navigation.swift:95` `chevron.right` 9 semibold, rotated 90 | traced SVG chevron turned by GPUI | the system chevron turned by the renderer (3 degree steps, cached); the hover-coloured variant keeps its SVG |
| Terminal toolbar | `TerminalPaneView.swift:49-59` `.castle(.plain, size: .small)`: 13 medium | Lucide, box 15 | 13 medium; status line `info.circle`/`exclamationmark.triangle.fill` 13 |
| Files view | `FilesView.swift:47,52,131,208,248` | Lucide, boxes 9-13 | 13 semibold / 11 / 11 / 13 / 10 semibold |
| Log error tile | `ErrorScreens.swift:19` 28 regular | `triangle-alert` 28 | 28 |
| Steps | `StepProgressView.swift:102-104` 15 regular | `circle-check-fill`, `circle-x`, 16 | `checkmark.circle.fill`, `xmark.circle.fill`, 15 |

### 2b. Shell, containers, settings, about, first run, install, menu bar (`crates/desk_ui`)

| Place | Swift (file:line, symbol, point, weight, colour/mode) | Rust before (file:line, Lucide id, box) | Rust after (SF symbol, point, weight, mode) |
|---|---|---|---|
| Sidebar rows | Navigation.swift:39 `SidebarRow`, symbols from Sidebar.swift:44, 15 regular, frame 20 | shell/sidebar.rs:151 `icon_of(page)`, 16 | per page: containers `shippingbox` (default), volumes `externaldrive` (`hard-drive:externaldrive`), images `square.stack.3d.up` (default), networks `network` (`globe:network`), pods `circle.hexagongrid` (`package:circle.hexagongrid`), services `point.3.connected.trianglepath.dotted` (`network:point.3.connected.trianglepath.dotted`), machines `server.rack` (default), monitor `gauge.with.dots.needle.33percent` (`chart-line:...`), commands `terminal`, about `info.circle`, settings `gearshape` (defaults); all `.point(15).weight(Regular)` |
| Sidebar hide toggle | Navigation.swift:66 `sidebar.leading`, 13 regular | sidebar.rs:80 `toolbar_icon_button_over("panel-left")` (kit) | symbol is right (default `sidebar.leading`); size comes from the kit (see Kit gaps) |
| Toolbar: Open in New Window | ShellView.swift:131 `macwindow.badge.plus`, ToolbarIconButtonStyle (15 regular) | shell/toolbar.rs:645 `arrow-up-right`, kit button | `arrow-up-right:macwindow.badge.plus` (kit draws at its size) |
| Engine picker label chevron (subtitle) | ShellView.swift:355 `chevron.down` 8 bold, text3 | shell/toolbar.rs:195 `chevron-down`, 9 | `chevron.down`, `.point(8).weight(Bold)` |
| Engine picker row check | ShellView.swift:494 `checkmark` caption(11) semibold, accent | shell/toolbar.rs:720 `check`, 14 | `checkmark`, `.point(11).weight(Semibold)` |
| Engine picker foot rows (New Machine / Manage Machines) | ShellView.swift:397/400 `IconLabel` -> `plus` / `server.rack`, 13 medium | shell/toolbar.rs:757 `footer_row` `plus`/`server`, 14 | defaults `plus` / `server.rack`, `.point(13).weight(Medium)` |
| Connection switcher trigger chevron | ShellView.swift:339 `chevron.down` caption semibold (full label) | shell/switcher.rs:164 `chevrons-up-down`, 12 | `chevron.down` (`chevrons-up-down:chevron.down`), 11 semibold; compact variant 8 bold (ShellView.swift:355) |
| Connection switcher row check | ShellView.swift:494 `checkmark` 11 semibold | shell/switcher.rs:230 `check`, 14 | `checkmark`, `.point(11).weight(Semibold)` |
| Connection switcher kind tile, row kind icon (laptop/server/lock/box), Add Remote Host `globe`, `arrow-right`, `sliders-horizontal`, `triangle-alert` notice | none: Swift's picker is a machine list with status dots; the SSH connection switcher is Rust-only | switcher.rs:77, 253, 524, 551, 590s, 738 | left alone: default symbol of the id at the default size (no exact Swift counterpart) |
| Containers list: sort and filter button | ContainersView.swift:149 `line.3.horizontal.decrease.circle` (`.fill` while a filter is on), ToolbarIconButtonStyle(menu) | containers/list.rs:62 `list-filter-sf`, kit | `list-filter-sf:line.3.horizontal.decrease.circle`, and `...circle.fill` when `filter != All` |
| Containers list: Refresh, New | ContainersView.swift:135/141 `plus`, `arrow.clockwise` | list.rs:73/79 `refresh-cw`, `plus`, kit | defaults are the same symbols; size from the kit |
| Containers search field | ContainersView.swift:97 `magnifyingglass` body regular, text3 | list.rs:253 `.icon("search")`, kit text field | default symbol is right; size from the kit |
| Stopped fold chevron | InactiveFold.swift:42 `chevron.right` 11 semibold (turned a quarter when open), text2 | list.rs:384 `chevron-right`/`chevron-down`, 12 | `chevron.right`/`chevron.down`, `.point(11).weight(Semibold)` |
| Project row disclosure | OutlineRow.swift:264 `chevron.right` 11 semibold, text2 | list.rs:579 `chevron-right`/`chevron-down`, 14 | same symbols, `.point(11).weight(Semibold)` |
| Row action slots (stop/start/resume, delete, open in browser) | OutlineRow.swift:310 symbols `stop.fill`, `play.fill`, `trash`, `link` (ContainersListModel.swift:368, ContainerRows.swift:73-79), 12 medium, text2 | list.rs:494 `slot()`, `stop-fill`/`play-fill`/`trash`/`link`, 14 | same symbols (defaults match), `.point(12).weight(Medium)` |
| Container tile glyph | OutlineRow.swift:290 / ContainerRows.swift:26: `imageSymbol` (ContainersListModel.swift:342): databases `cylinder.split.1x2`, cache `bolt.horizontal`, web `globe`, languages `chevron.left.forwardslash.chevron.right`, metrics `chart.xyaxis.line`, base images `terminal`, else `shippingbox`; 14 semibold white | containers/tile.rs:78 `glyph_of(image)`, 16 | new `symbol_of_image(image)` (tile.rs) with `.symbol(..)`, `.point(14).weight(Semibold)`, white. `glyph_of` and its test are unchanged. |
| Compose project mark | OutlineRow.swift:283, ContainerRows.swift:23: `square.stack.3d.up.fill` 19 regular, hierarchical in the project hue | tile.rs:97 `layers`, 24 | `layers:square.stack.3d.up.fill`, `.point(19).weight(Regular).hierarchical()` |
| Container detail head tile | ContainerRows.swift:23-26 (same tile) | detail.rs:125 uses `container_tile` | follows tile.rs |
| Info tab: copy button | InfoView.swift:67, CopyButton.swift:134: `doc.on.doc` 13 medium | containers/detail.rs:379 `copy`, 14 | `doc.on.doc` (default), `.point(13).weight(Medium)` |
| Info tab: Open port button glyph | no glyph in Swift's port rows | detail.rs:578 `.glyph("globe")`, kit Button | left (kit Button; default symbol `globe`) |
| New Container: add row `plus` | NewContainerSheet.swift:233 `plus` caption semibold | sheets.rs:268 `plus`, 12 | `.point(11).weight(Semibold)` |
| New Container: host arrow container | NewContainerSheet.swift:116 `arrow.right` caption regular | sheets.rs:521 `arrow-right`, 12 | `.point(11).weight(Regular)` |
| New Container: remove row | NewContainerSheet.swift:243 `minus.circle` bare (13 regular), text2 | sheets.rs:840 `circle-minus`, 14 | `minus.circle` default symbol, `.point(13).weight(Regular)` |
| Stats tab not-running empty state | Page.swift:110 `EmptyListView` default symbol `tray`, 20 medium, text2 | tabs/stats.rs:433 `.glyph("chart-line")` kit EmptyState | `chart-line:tray` (point/weight need the kit) |
| Terminal tab not-running | DetailView.swift:60 `QuietNote`: text only, no symbol | tabs/terminal.rs:219 `.glyph("terminal")` kit EmptyState | left (no Swift counterpart; draws the default `terminal` symbol) |
| Containers context menu rows (`MenuRow.icon`: play-fill, stop-fill, rotate-cw, file-text, trash, octagon-x, terminal, folder, globe, copy) | ContainerRows.swift:92-137: plain `Button("Stop")` etc. with no symbols | list.rs:773-868 | left; Swift's menu has no symbols (see Kit gaps) |
| Containers empty/engine screens | Page.swift:130 / EngineOffView.swift:173: `shippingbox` or `power`, 20 medium; the tile 56 | containers/screens.rs ids `box`, `power`, drawn by `crate::screens` (screens.rs:375, `icon(sc.glyph, 18.0, ..)`) | ids already map to the right symbols (`shippingbox`, `power`); point/weight live in `crate::screens` (not my file): `.point(20).weight(Medium)` |
| Settings window pane rows | SettingsWindowView.swift:25 `SidebarRow(symbol:)` 15 regular: General `gearshape`, Colima `shippingbox`, Docker `externaldrive.connected.to.line.below` (SettingsFeature.swift:21) | settings/view.rs:405 `pane.icon()` (`settings`/`package`/`plug`), 16 | General, Colima by default; Docker `plug:externaldrive.connected.to.line.below`; `.point(15).weight(Regular)` |
| Settings: Colima missing notice | NoticeBox draws no symbol (SettingsView.swift:164) | settings/view.rs:795 `triangle-alert-fill`, 16 | left (a Rust addition; default `exclamationmark.triangle.fill`) |
| Settings: Copy (install command) | SettingsView.swift:171 `CopyButton(symbol: "doc.on.doc")` -> `IconLabel` 13 medium | settings/ui.rs:188 kit Button `.glyph(..)` | default symbol right; size from the kit |
| About | AboutViews.swift:49 `model.symbol` (`shippingbox`) 44 only as the gallery fallback; the app shows its own icon | about/view.rs:264 `ui::app_icon` picture | no symbol drawn; left |
| First run | FirstRunView.swift:80,126 `checkmark.circle.fill` (step done), FirstRunEngineLine.swift:20 `info.circle` 12; the Rust first run is an engine list (different design) | first_run/view.rs:356 `.glyph("box")` kit EmptyState | left (no Swift counterpart) |
| Install: head tile | ErrorScreens.swift:19 `exclamationmark.triangle`, :53 `shippingbox`, both 28 regular in a 56 tile | install/view.rs:233 `glyph` (`box`, `triangle-alert`, `circle-check`), 28 | defaults match (`shippingbox`, `exclamationmark.triangle`; done `checkmark.circle`), `.point(28).weight(Regular)` |
| Install: step done marker | StepProgressView.swift:102 `checkmark.circle.fill` 15 green; `xmark.circle.fill` 15 red | install/view.rs:828 a green 22 disc with a `check` 13 inside; failed: a drawn `!`/disc | left: Rust draws a disc plus a check, Swift one filled symbol; swapping it changes the drawing, not just the symbol (see Kit gaps) |
| Menu bar panel rows | MenuBarView.swift:449 `checkmark` caption semibold (Use for docker), :471 `chevron.right` caption semibold text3 (submenu); action rows have no symbols | menubar/panel.rs:228 row glyphs, :477 `layers`/`box` | left: Swift's menu is plain system text; Rust's icons have no Swift counterpart (draw the default symbols) |
| Launch / window icon | not a symbol | launch.rs:29 png | none |

### 2c. Images, volumes, networks, pods, services, machines, commands, monitor, migrate

## Icon places

| Place | Swift (file:line, symbol, point, weight, colour/mode) | Rust before (file:line, Lucide id, box) | Rust after |
|---|---|---|---|
| Images/Volumes/Networks row tile | `CastleDesign/Navigation.swift:130` ListRow: symbol, `.system(size: callout)` 15, regular, text2. Symbols: shippingbox (`ImagesView.swift:226`), externaldrive (`VolumesView.swift:189`), point.3.connected.trianglepath.dotted (`NetworksView.swift:193`) | `images/shared.rs:50` `tile()`, glyph by caller: `box`, `hard-drive`, `network`; box 16 | `shippingbox` (default of `box`), `externaldrive` (id `hard-drive:externaldrive`), `point.3.connected.trianglepath.dotted` (id `network:point.3.…`); 15, Regular |
| Images/Volumes/Networks empty list screen | `Page.swift:98` EmptyListView: symbol, 20, medium, text2 (`ImagesView.swift:141`, `VolumesView.swift:142`, `NetworksView.swift:102`) | `images/shared.rs:373` `StatusScreen`, glyph `box` / `hard-drive` / `network`; box 26 | same three symbols as the row tile; 20, Medium (28 Regular when `warn`, Swift `ErrorScreen`) |
| Link card chevron (Networks "Containers", Volumes "Used by") | `NetworkDetailView.swift:44` chevron.right, `.castle(.caption)` 11, regular, text3 | `images/shared.rs:306` `chevron-right`; box 12 | `chevron.right`; 11, Regular |
| Prune note dismiss "x" (Images) | `ImagesView.swift:351` a "Dismiss" text button, no symbol | `images/shared.rs:483` `x`; box 12 | left as Lucide: `.lucide()` (Swift draws no symbol) |
| Error banner dismiss "x" (Networks) | no symbol in Swift (text button) | `images/shared.rs:512` `x`; box 12 | left as Lucide: `.lucide()` |
| Sort button (Images, Volumes, Networks) | `ImagesView.swift:197`, `VolumesView.swift:121`, `NetworksView.swift:183` `IconLabel(_, symbol: "arrow.up.arrow.down")`: 13, medium (`Components.swift:173`) | `images/shared.rs:587` `chevrons-up-down`; box 13 | `arrow.up.arrow.down` (id `chevrons-up-down:arrow.up.arrow.down`); 13, Medium |
| Files tab entries (Images, Volumes) | `DeskFiles/FilesView.swift:194-208` folder.fill / doc, `.system(size: body)` 13, regular (Swift colour link for folders, kept as Rust's text2) | `images/shared.rs:764` `folder` / `file`; box 15 | `folder.fill` (id `folder:folder.fill`) / `doc` (id `file:doc`); 13, Regular |
| Toolbar: Refresh (Images, Volumes, Networks, Pods, Machines, Monitor) | `arrow.clockwise`, ToolbarIconButtonStyle 15 regular | `ToolbarItem::icon(.., "refresh-cw")` | unchanged (default `arrow.clockwise`) |
| Toolbar: Prune (Images, Volumes, Networks) | `ImagesView.swift:68`, `VolumesView.swift:69`, `NetworksView.swift:122`: `trash.slash` | `"trash"` | id `trash:trash.slash` |
| Toolbar: Import image | `ImagesView.swift:74`: `square.and.arrow.down` | `"arrow-down"` | id `arrow-down:square.and.arrow.down` |
| Toolbar: Pull / New (`plus`), Run (`play`) | `plus`, `play` | `"plus"`, `"play"` | unchanged (defaults match) |
| Networks create sheet "Advanced" disclosure | `CreateNetworkSheet.swift:29` chevron.right, `.castle(.caption, .semibold)` 11, rotated 90 degrees when open | `networks/view.rs:769` `chevron-right` / `chevron-down`; box 12 | same symbols (`chevron.right` / `chevron.down` stand in for the rotation); 11, Semibold |
| Volumes detail "Copy mountpoint" button | `VolumesView.swift:244` CopyButton iconOnly `doc.on.doc`, 13 medium | `volumes/view.rs:550` kit `Button(ButtonRole::Icon).glyph("copy")` | not mine (kit Button draws it); default symbol already `doc.on.doc` (see Kit gaps) |
| Search field magnifier / empty "no match" glyph (Images, Volumes, Networks, Monitor empty) | `magnifyingglass` body 13 text3 | `text_field(..).icon("search")`, `EmptyState::glyph("search")` / `"chart-line"` | kit-owned, not edited (see Kit gaps) |
| Pods/Services toolbar: Sort & Filter | `KubernetesView.swift:201` `ToolbarMenuLabel("line.3.horizontal.decrease.circle")`, `.fill` while a filter is on | `pods/page.rs:613` `list-filter-sf`; box kit | id `list-filter-sf:line.3.horizontal.decrease.circle` / `….circle.fill` when `filtered` |
| Pods toolbar: Delete (`trash`), Turn Off (`power`) | `KubernetesView.swift:144`, `:166` | `"trash"`, `"power"` | unchanged (defaults match) |
| Pods/Services centred states: engine off tile | `EngineOffView.swift:171-173`: `power` or `shippingbox` (Colima missing), 20, medium, text2 / accent while busy, in the 44 tile | `pods/form.rs:215` `CentredState`; ids `power`, `package`; box 22 | `power`, `shippingbox`; 20, Medium |
| Pods empty lists ("No pods here", "No running pods", "No services here") | `KubernetesView.swift:214-219` `EmptyListView(title:sentence:)` -> default symbol `tray`, 20 medium | `pods/page.rs:855,877` `package`; box 22 | id `package:tray`; 20, Medium |
| Kubernetes off / turning on | `KubernetesView.swift:578,608` `helm`, `.system(size: 40, weight: .light)`, text3, no tile | `pods/states.rs:239,346` `compass`, inside the 44 tile; box 22 | id `compass:helm`; 20, Medium (see Kit gaps / layout note) |
| Kubernetes error states | `KubernetesView.swift:92` ErrorScreen `exclamationmark.triangle` 28 regular in a 56 tile | `pods/states.rs:377-401` `key`, `terminal`, `wifi-alert`, `triangle-alert`, in the 44 tile; box 22 | defaults (`key`, `terminal`, `wifi.exclamationmark`, `exclamationmark.triangle`); 20, Medium (Swift has no screen for key / kubectl / unreachable) |
| Pods "No cluster" state | no Swift view | `pods/states.rs:438` `compass` | `safari`; 20, Medium (kept the id's default) |
| Machines toolbar: Restart | `MachinesView.swift:73` `arrow.clockwise.circle` | `"rotate-cw"` | id `rotate-cw:arrow.clockwise.circle` |
| Machines toolbar: Stop `stop.fill`, Start `play.fill`, New `plus`, Refresh | same names | `stop-fill`, `play-fill`, `plus`, `refresh-cw` | unchanged (defaults match) |
| Machines toolbar: Force Stop (`xmark.octagon`) | `MachinesView.swift:69` | no Rust call site draws a Force Stop button in `machines/page.rs` | nothing to edit (see Kit gaps) |
| Machines empty / error tile | `MachinesView.swift:151` `server.rack`, `.system(size: 28, weight: .regular)`; ErrorScreen `exclamationmark.triangle` 28 regular | `machines/page.rs:794` `server`, `triangle-alert`; box 28 | `server.rack`, `exclamationmark.triangle`; 28, Regular |
| Machines list row tile | `MachinesListView.swift:37` ListRow `server.rack`, 15 regular | `machines/page.rs:859` `server`; box 18 | `server.rack`; 15, Regular |
| Machines list row: Docker badge | `MachinesListView.swift:77` `Label("Docker", systemImage: "apple.terminal")`, caption semibold | `machines/page.rs` `text_badge`, word only | new `castle_kit::text_badge_with_symbol(.., "terminal:apple.terminal", ..)`: 11 pt semibold symbol, 4 pt gap, drawn only where a symbol provider is installed; Linux still draws the word alone |
| Machine detail: Edit / Containers / Delete buttons | `MachineDetailView.swift:68-80` IconLabel `slider.horizontal.3`, `shippingbox`, `trash`, 13 medium | `machines/detail.rs:231-254` kit `Button.glyph("sliders-horizontal" / "box" / "trash")` | not mine (kit Button); defaults are the same symbols |
| Machine detail info copy button | `MachineInfoView.swift:113` CopyButton iconOnly `doc.on.doc` 13 medium | `machines/detail.rs:140` `copy`; box 14 | `doc.on.doc`; 13, Medium |
| Machine sheet: engine choice radio | `MachineSheetView.swift:168` `checkmark.circle.fill` / `circle`, `.system(size: 15)`, regular | `machines/sheet.rs:237` `circle-check-fill` / `circle`; box 18 | same symbols; 15, Regular |
| Machine sheet: estimate clock | `MachineSheetView.swift:94` `Label(_, systemImage: "clock")` at `.castle(.caption)` 11 | `machines/sheet.rs:542` `clock`; box 13 | `clock`; 11, Regular |
| Machine sheet: Advanced chevron | `MachineSheetView.swift:99` `chevron.down` / `chevron.right`, 10 semibold | `machines/sheet.rs:570` same Lucide ids; box 12 | same symbols; 10, Semibold |
| Machine sheet: remove mount | `MachineSheetView.swift:194` `minus.circle` (bare image in a plain button, 13 regular, text2) | `machines/sheet.rs:769` `x`; box 12 | `minus.circle` (id `x:minus.circle`); 13, Regular |
| Machine sheet: copy command | `MachineSheetView.swift:221` CopyButton small, `doc.on.doc`, 13 medium | `machines/sheet.rs:879` `copy`; box 14 | `doc.on.doc`; 13, Medium |
| Monitor toolbar: Pause / Resume | `MonitorView.swift:68` `pause.fill` / `play.fill` | `"pause"` / `"play"` | ids `pause:pause.fill` / `play:play.fill` |
| Monitor toolbar: Update Frequency | `MonitorView.swift:78` `ToolbarMenuLabel("clock.arrow.circlepath")` | `"clock"` | id `clock:clock.arrow.circlepath` |
| Monitor toolbar: Stop | `MonitorView.swift:84` `xmark.circle` | `"circle-x"` (default `xmark.circle.fill`) | id `circle-x:xmark.circle` |
| Monitor toolbar: Open | `MonitorView.swift:62` `arrow.up.forward.app` | `"square-arrow-out-up-right"` (default `arrow.up.forward.square`) | id `square-arrow-out-up-right:arrow.up.forward.app` |
| Monitor sort chevron | `MonitorView.swift:150` `chevron.up` / `chevron.down`, `.system(size: caption-2 = 9, weight: .bold)`, text2 | `monitor/view.rs:590` `chevron-up` / `chevron-down`; box 9 | same symbols; 9, Bold |
| Monitor fold chevron | `MonitorView.swift:246` `chevron.right` / `chevron.down`, `.system(size: caption 11, weight: .semibold)` | `monitor/view.rs:712`; box 11 | same symbols; 11, Semibold |
| Monitor row glyph | `MonitorView.swift:211,217,258` `server.rack` (every machine) / `shippingbox` (container), `.system(size: body 13)`, text2, 18 frame | `monitor/view.rs:621,653,759` `server` / `plug` / `box`; box 14 | `server.rack` (also for the non-Colima `plug` rows, id `plug:server.rack`), `shippingbox`; 13, Regular |
| Commands "Get started" header | `CommandsView.swift:113` `sparkles`, `.system(size: callout)` 15 | `commands/view.rs:415` `sparkles`; box 15 | `sparkles`; 15, Regular |
| Commands group header | `CommandsView.swift:163` `group.symbol` = shippingbox, terminal, helm (`CommandBuilder.swift:115-117`), callout 15 | `commands/view.rs:493` `g.icon` = `box`, `terminal`, `package` (from `desk_state::commands`); box 15 | `shippingbox`, `terminal`, `helm` (Kubernetes group: `.symbol("helm")` when `g.id == "kubernetes"`); 15, Regular |
| Commands stopped / failed banner | `CommandsView.swift:71` NoticeBox: text and a Start button, no symbol | `commands/view.rs:338` `octagon-x-fill` / `triangle-alert-fill`; box 16 | left as Lucide: `.lucide()` |
| Commands Copy buttons | `CommandsView.swift:191` CopyButton small `doc.on.doc` | `ui::small_button_glyph` (settings, kit Button) | not mine |
| Migrate result mark | `MigrateSheet.swift:157` bare `Image(systemName:)` `checkmark.circle.fill` / `exclamationmark.triangle.fill` (body 13, regular, green / orange) | `migrate/view.rs:524` `circle-check-fill` / `triangle-alert-fill`; box 16 | same symbols; 13, Regular |
| Migrate notice and warnings triangle | `MigrateSheet.swift:61,95` NoticeBox: text only, no symbol | `migrate/view.rs:203,428` `triangle-alert-fill`; box 14 | left as Lucide: `.lucide()` |
| Migrate picker chevrons | `MigrateSheet.swift:248` `chevron.up.chevron.down` caption | `forms::Picker` (kit) | kit-owned |
| Spinners (Migrate busy, Pods "working") | `ProgressView` | `loader` | no SF symbol; stays Lucide (the map has no entry) |
| Services page | `KubernetesView.swift` (shares Pods toolbar and states) | `services/mod.rs` draws no icon; the table, toolbar and states live in `pods/` | covered by the Pods rows |

### 2d. Connections, screens, notices, job rows


| Place | Swift (file:line, symbol, point, weight, colour/mode) | Rust before (file:line, Lucide id, box) | Rust after (SF symbol, point, weight, mode) |
|---|---|---|---|
| Connections toolbar: Refresh | `FeatureMachines/MachinesView.swift:50` `arrow.clockwise`; toolbar icon button `CastleDesign/PageToolbar.swift:284` (`.font(.system(size: 15, weight: .regular))`) | `connections/view.rs:581` `ToolbarItem::icon("refresh","rotate-cw")` (kit toolbar) | unchanged: default `arrow.clockwise`. Point/weight are the kit toolbar's (see Kit gaps) |
| Connections toolbar: Select | no Swift counterpart: chosen by analogy to the checklist mark (`Feedback/ToolChecklistView.swift`, list of tools); `checklist` is the id's own default | `view.rs:588` `list-checks` (kit toolbar) | edited: `"list-checks:checklist"` (same symbol as the default, now named so the pairing is explicit) |
| Search field in the list header | `FeatureImages/ImagesView.swift:183` (and `FeatureVolumes/VolumesView.swift:104`) `magnifyingglass`, `.castle(.body)` = 13 regular, `p.text3` | `view.rs:684` `.icon("search")` (kit `text_field`) | unchanged: default `magnifyingglass` (kit draws it at its own size; Kit gaps) |
| Search field in the Add sheet (SSH hosts filter) | same as above | `connections/sheet.rs:191` `.icon("search")` | unchanged: default `magnifyingglass` |
| Row context menu (Use, Edit…, Test Connection, Duplicate, Copy SSH Command, Open in Terminal, Remove…) | no Swift counterpart for the icons: the Swift `.contextMenu` of a machine row is text only (`FeatureMachines/List/MachinesListView.swift:53-72`) | `view.rs:942-953` `check`, `pencil`, `rotate-cw`, `copy`, `terminal`, `terminal`, `trash` (kit `MenuRow`) | unchanged: defaults `checkmark`, `pencil`, `arrow.clockwise`, `doc.on.doc`, `terminal`, `terminal`, `trash` (the names the Swift app uses for the same jobs: `CopyButton` `doc.on.doc`, `ImagesFeature.swift:163` `terminal`, `ImagesView.swift:249` `trash`). A `MenuRow` icon cannot be `.lucide()`; see Kit gaps |
| Group / Sort menu button: chevron after the words | no Swift counterpart for a "Group: Tag" button; nearest is the target switcher chip: `FeatureShell/ShellView.swift:339` `chevron.down`, `.castle(.caption,.semibold)` = 11 semibold (`:355` is 8 bold in the compact label) | `connections/menus.rs:71` `chevron-down`, box 12, TEXT2 | edited: `chevron.down`, point 11, Semibold, monochrome |
| Detail card "More" button (the ⋯) | no Swift counterpart in a detail card; nearest: `DeskFiles/FilesView.swift:165` `ellipsis` in `ToolbarIconButtonStyle` (system 15 regular, `PageToolbar.swift:284`) | `menus.rs:64` `ellipsis`, box 14, TEXT | edited: `ellipsis`, point 14 (Swift 15, held to the 14 box so it is not cut), Regular |
| Detail card header: kind mark in the 36 tile | no Swift counterpart for a connection; nearest: the machine list row `CastleDesign/Navigation.swift:133` `ListRow` symbol `.font(.system(size: CastleScale.callout))` = 15 regular, `server.rack` (`MachinesListView.swift:37`); Kubernetes is `circle.hexagongrid` (`FeatureShell/Sidebar.swift:50`, Pods) | `view.rs:468,1309` `server` / `lock` (TLS) / `package` (cluster), box 18, ACCENT | edited: point 15, Regular. `server` = `server.rack`, `lock` = `lock` (by analogy: no Swift padlock mark), cluster id now `"package:circle.hexagongrid"` |
| Empty list: "Connections could not be read" | `CastleDesign/Feedback/ErrorScreens.swift:19` `exclamationmark.triangle`, system 28 regular, `p.orangeInk` in a 56 tile | `view.rs:504` `.glyph("triangle-alert")` (kit `EmptyState`) | unchanged: default `exclamationmark.triangle`. Kit draws it at 36-box x 0.8125 = 29 pt in TEXT3 (Kit gaps) |
| Empty list: "No connections yet" | no Swift counterpart: by analogy to the Machines page's empty mark, `FeatureMachines/MachinesView.swift:151` `server.rack` (system 28 regular, `p.text2`); empty lists in Swift are `CastleDesign/Page.swift:130` (20 medium in a 44 tile) | `view.rs:511` `.glyph("plug")` (kit `EmptyState`) | edited: `"plug:server.rack"` (the `powerplug` default is not a symbol the Swift app uses). Point/weight are the kit's |
| Empty list button "Add from ~/.ssh/config" | no Swift counterpart: a document mark (`doc.text`, the id's default) | `view.rs:520` `.glyph("file-text")` (kit `Button`) | unchanged: default `doc.text` |
| Selection bar button "Run on N…" | `FeatureMachines/Detail/MachineStatsView.swift:35` `IconLabel("Start", symbol: "play.fill")`, `IconLabel` default size 13 (`CastleDesign/Components.swift:173`: system 13, medium) | `connections/fleet/parts.rs:222` `.glyph("play")` (kit `Button`) | edited: `"play:play.fill"` (Swift's start mark is filled; the default `play` is the outline one). Point/weight are the kit's |
| Row star (favourite) | no Swift counterpart (the Swift app has no favourites); `star` is the PullSheet mark (`FeatureImages/PullSheetView.swift:68`) | `view.rs:999` `star` / `star-fill` (kit `icon_button`) | unchanged: defaults `star` / `star.fill` |
| Row ticks in Select mode | `Feedback/ConfirmDialog.swift:72` `checkmark.square.fill` / `square`, `.castle(.callout)` = 15, accent / text2 | `fleet/parts.rs` `with_check` (kit `checkbox`, drawn as a shape, no icon id) | left alone: kit-drawn box, not an icon site of this crate |
| Sentence banners (not reachable, watch, errors) | `Forms/FormRows.swift:40` `exclamationmark.triangle.fill`, `.castle(.caption)`; failures `xmark.circle.fill` (`ToolChecklistView.swift:191`) | `view.rs:1388-1462` `sentence_banner` (kit; ids from `BannerVariant::glyph`) | unchanged (kit-owned): `exclamationmark.triangle.fill`, `xmark.octagon.fill`, `info.circle`, `person.crop.circle.badge.exclamationmark`. See Kit gaps for the error one |
| Status dots (chips, rows) | `CastleDesign/Components.swift:6` `StatusDot` is a filled `Circle`, not a symbol | `view.rs`, `menus.rs` `status_dot` | left alone: drawn shape |
| Add sheet: "Open a terminal to accept the key" button | no Swift counterpart: `terminal` is the symbol the Swift app uses for terminals (`ImagesFeature.swift:163`, `CommandBuilder.swift:116`) | `sheet.rs:475` `.glyph("terminal")` | unchanged: default `terminal` |
| Add sheet: SSH host row that is a pattern (`*`) | no Swift counterpart: `minus` as Swift's "not applicable" mark `Feedback/EngineChoiceView.swift:177`, `.font(.system(size: 10, weight: .semibold))`, `p.text2` | `sheet.rs:252` `minus`, box 14, TEXT3 | edited: `minus`, point 10, Semibold |
| Add sheet, Import tab: "No remote Docker contexts" mark | no Swift counterpart: by analogy to `FeatureMachines/MachinesView.swift:151` `server.rack`, system 28 regular, `p.text2` | `sheet.rs:647` `plug`, box 28, TEXT3 | edited: `"plug:server.rack"`, point 28 (= box), Regular |
| Add sheet: "Edit in ~/.ssh/config…" button | no Swift counterpart: a document mark | `sheet.rs:851` `.glyph("file-text")` | unchanged: default `doc.text` |
| Add sheet: action chooser, the chosen row's check | no Swift counterpart: the chosen-row check of the target switcher, `ShellView.swift:494` `checkmark`, `.castle(.caption,.semibold)` = 11 semibold, `p.accent` | `connections/fleet/sheets.rs:122` `check`, box 14, ACCENT | edited: `checkmark`, point 11, Semibold |
| Progress sheet: done mark | `Feedback/StepProgressView.swift:102` `checkmark.circle.fill`, system 15 (regular), `p.green` | `fleet/sheets.rs:375` `circle-check-fill`, box 16, GREEN | edited: `checkmark.circle.fill`, point 15, Regular |
| Progress sheet: failed mark | `StepProgressView.swift:104` `xmark.circle.fill`, system 15, `p.red` | `fleet/sheets.rs:380` `circle-x`, box 16, RED | edited: `xmark.circle.fill`, point 15, Regular |
| Progress sheet: skipped mark | no Swift counterpart: the circle family of the step marks; `minus.circle` is Swift's `FeatureMachines/Sheet/MachineSheetView.swift:194` | `fleet/sheets.rs:385` `minus`, box 16, TEXT3 | edited: `"minus:minus.circle"`, point 15, Regular |
| Progress sheet: cancelled mark | no Swift counterpart: same family (`stop.circle`, the id's default) | `fleet/sheets.rs:390` `circle-stop`, box 16, TEXT3 | edited: `stop.circle`, point 15, Regular |
| Progress sheet: waiting mark and running arc | `StepProgressView.swift:93-99` a stroked `Circle` and a `ProgressView` spinner (no symbols) | `fleet/sheets.rs:349-366` a drawn circle and `status_shape(Arc)` (no icon id) | left alone: not symbols in either app |
| Error / empty screen tile, warning (`machines_error`, list could not be read) | `ErrorScreens.swift:19` `exclamationmark.triangle`, system 28 regular, `p.orangeInk`, tile 56 | `screens.rs:375` `triangle-alert`, box 18 in a 36 tile, ORANGE_INK | edited: `exclamationmark.triangle` (default), point 18 (28 x 36/56), Regular |
| Error / empty screen tile, others (`no_machine`, stopped, starting, start failed: `power`; no Colima: `box`) | `Feedback/EngineOffView.swift:171-173` `power` / `shippingbox`, system 20 medium, `p.text2`, tile 44; empty page `Page.swift:130` 20 medium | `screens.rs:375` `power` / `box`, box 18 in a 36 tile, TEXT2 | edited: `power`, `shippingbox` (defaults), point 16.4 (20 x 36/44), Medium |
| Screen tile for the page notices that the shell builds (`NoticeReason`) | same as above; Kubernetes is `circle.hexagongrid` (`Sidebar.swift:50`), Docker `shippingbox` (`FeatureContainers/ContainersView.swift:215`) | `screens.rs:203` `n.glyph()` = `box` / `compass` / `layers` (from `desk_state/src/shell.rs:295`) | edited: new `notice_glyph()` maps `compass` to `"compass:circle.hexagongrid"` and `layers` to `"layers:shippingbox"`; `box` stays `shippingbox`; point 16.4, Medium as above |
| Screen "progress" line spinner ("Starting Docker…") | `StepProgressView.swift:96` `ProgressView` spinner (no symbol) | `screens.rs:397` `loader`, box 12, ACCENT | edited: `.lucide()` (the id has no symbol anyway; now explicit) |
| Screen code line "Copy" button | `ErrorScreens.swift:32`, `EngineOffView.swift:199` `CopyButton("Copy", symbol: "doc.on.doc")` | `screens.rs:442` `.glyph("copy")` (kit `Button`) | unchanged: default `doc.on.doc` |
| Page notices (`notices.rs`): tile, "Docker on a cluster" | `Page.swift:130` empty tile: system 20 medium, `p.text2` on `p.fill`, tile 44; Docker mark `shippingbox` | `notices.rs:201` `box`, box 18 in a 36 tile, TEXT2 | edited: `shippingbox`, point 16.4 (20 x 36/44), Medium |
| Page notices: tile, "no Kubernetes" | same; `circle.hexagongrid` (`Sidebar.swift:50`) | `notices.rs:202` `compass` | edited: `"compass:circle.hexagongrid"`, point 16.4, Medium |
| Page notices: tile, Commands on a host / cluster | same; Commands is `terminal` (`Sidebar.swift:54`) | `notices.rs:203` `terminal` | edited: `terminal` (default), point 16.4, Medium |
| Notices' buttons | text-only buttons (`ErrorScreens.swift:25`) | `notices.rs` (no glyph) | nothing to do |
| Job row: running mark | `StepProgressView.swift:96` `ProgressView` (no symbol) | `job_row.rs:105,235` `loader`, box 16, ACCENT | edited: `.lucide()` (spinner; no symbol) |
| Job row: failed mark | no Swift job row: failure mark by analogy to `StepProgressView.swift:104` / `ToolChecklistView.swift:191` `xmark.circle.fill`, system 15, red | `job_row.rs:106` `triangle-alert`, box 16, RED_INK | edited: `"triangle-alert:xmark.circle.fill"`, point 15, Regular |
| Job row: done mark | no Swift job row: success mark by analogy to `StepProgressView.swift:102` `checkmark.circle.fill`, system 15 | `job_row.rs:107` `circle-check`, box 16, GREEN_INK | edited: `"circle-check:checkmark.circle.fill"`, point 15, Regular (the default `checkmark.circle` is the outline one) |
| Job row buttons (Cancel, Retry, Edit…, Dismiss) | text-only | `job_row.rs` (no glyph) | nothing to do |
| Placeholder page: toolbar `+` | `FeatureShell/Surfaces.swift:167` `plus` in `ToolbarIconButtonStyle` (a gallery stand-in, not a product page) | `placeholder.rs:30` `plus` (kit `toolbar_icon_button`) | unchanged: default `plus` |
| Permissions (`permissions/**`) | n/a | no icon call at all | nothing to do |

Decision on tile marks: the Swift tiles are 44 / 56 pt, the Rust tiles 36 pt, and the 18 pt box may not change. A 20 or 28 pt symbol in an 18 pt box would be cut, so the Swift point keeps the Swift ratio to the tile (20 x 36/44 = 16.4; 28 x 36/56 = 18). If the owner wants the exact 20 / 28 pt, the tile and box must grow (a layout change, not mine to make).

Two choices that deviate from the literal Swift point because of a small box: the detail card's `ellipsis` (Swift 15, box 14, set to 14) and the tile marks above.

### 2e. Swift images that are not symbols

The Rust app already draws the llama tray icon (`desk_platform::mac::tray`, a template image) and the app icon from its own picture; neither is a symbol.


| Image | Where (file:line) | Size | Colour / mode |
|---|---|---|---|
| App icon, the brand llama on a white tile: `Sources/CastleDesign/Resources/AppIcon.png` and `AppIcon (2x png)` | loaded by `CastleDesign/BrandArt.swift:28` (`bundle?.image(forResource: "AppIcon")`), drawn by `AppIconView` `BrandArt.swift:49`; used at `FeatureAbout/AboutView.swift:58` (64 pt, `iconSize` at `:15`) and `FeatureFirstRun/FirstRunView.swift:47` (64 pt) | 256 x 256 px (1x) and 512 x 512 px (2x), resizable, `.high` interpolation, aspect fit | full colour (the "green llama on white", `BrandArt.swift:4`); not a template. If the resource is missing, a rounded square in `p.accentSoft` (corner 0.22 x size) |
| App bundle icon (Dock, Finder, Cmd-Tab): `Sources/ColimaDesk/AppIcon/ColimaDesk.icns` | copied into the app by `Scripts/build-app.sh:84`; `CFBundleIconFile` = `ColimaDesk` (`build-app.sh:98`) | 16 to 1024 px (largest 1024 x 1024) | full colour, same llama on white |
| Menu bar template, the llama: `Sources/CastleDesign/Resources/MenuBarTemplate.png` and `MenuBarTemplate (2x png)` | loaded by `BrandArt.swift:31-35` (`isTemplate = true`); drawn by `FeatureMenuBar/StatusIcon.swift:21-48` into an 18 x 18 pt `NSImage` (also `isTemplate = true`) | 18 x 18 px (1x), 36 x 36 px (2x); 18 x 18 pt | template: black on transparent, tinted by the system for a light or dark bar. Strength: running and error 1.0, stopped 0.4 (`StatusIcon.faint`), changing steps 0.4 to 1.0 over 5 frames (`StatusIcon.swift:30-37`) |
| Menu bar error badge, drawn in code on the llama (a filled disc with a cut-out `!`) | `FeatureMenuBar/StatusIcon.swift:57-70` (`drawBadge`), used at `:49` when the state is `error` | disc radius 4 pt at (14, 4.5) in the 18 x 18 pt canvas, halo 0.9 pt | black (`NSColor.black`) template, the `!` cut out with `.clear` compositing |
| Menu bar item placement | `ColimaDesk/RootView.swift:228` `MenuBarExtra(isInserted:)` with `MenuBarLabel` (`FeatureMenuBar/MenuBarView.swift:188-195`, `Image(nsImage: StatusIcon.image(...))`) | 18 x 18 pt | template, system tint |
| The same status icon shown inside the menu's panel and the gallery board | `FeatureMenuBar/MenuBarView.swift:263` (`renderingMode(.template)`, `p.text`); `FeatureMenuBar/Surfaces.swift:137` (`scaleEffect(2)`, frame 48 x 40, gallery only) | 18 x 18 pt (36 pt at 2x in the gallery) | template tinted `p.text` |
| About window mark in the design-system `AboutView` | `CastleDesign/Windows/AboutViews.swift:49` is an SF Symbol (`model.symbol`, system 44, `p.link` in a 96 tile): a symbol, not an image; the product About uses `AppIconView` above | n/a | n/a |
| Asset catalogs | none: no `.xcassets`, `.imageset` or `.appiconset` in the repo; no `Image("name")` and no `NSImage(named:)` call anywhere under `Sources/` | n/a | n/a |
| Drawn shapes that are not images or symbols (for the record) | `CastleDesign/Components.swift:6` `StatusDot` (circle); `:380` `TriangleShape` and the status shapes (dot, arc, bars, ring, diamond, triangle) in `StatusShapeView`; `Meter` / `IndeterminateMeter` (`:39`, `:57`); `Lists/OutlineRow.swift:283-290` gradient tile under a symbol | 10 x 10 box scaled to 14 / 16 pt (status), 8 pt dot | palette colours: green, accent, gray, orange, red |

## 3. Where the Mac still differs from Swift, and why

- **Rust-only icons.** The tray panel rows (house, layers, box) and the connection switcher carry icons where Swift's menu shows text only (the containers context menu already draws none in the picture). Removing them is a menu change, which this job may not make; they draw the symbol of their id.
- **Tile sizes.** Swift's empty and error tiles are 44 and 56 pt with a 20 and 28 pt symbol; the Rust tiles are 36 with an 18 pt box. The symbol keeps Swift's ratio (a 16.4 and 18 pt symbol) rather than overflowing the Rust tile; exact sizes need a bigger tile, a layout change.
- **Missing Swift controls.** Machines Force Stop (`xmark.octagon`) and the toolbar menus' trailing `chevron.down` (9 semibold) have no Rust control yet: behaviour or layout, not icon work.
- **Dismiss marks.** Swift shows a word where Rust has a small "x" (Images prune note, Networks error banner): left as Lucide.
- **Spinners** have no SF Symbol (Swift uses `ProgressView`): Lucide on both systems.
- **Hover-coloured chevrons** (transcript step rows) keep their SVG: a symbol bitmap cannot change colour on hover without a second bitmap.
- **Pressed look.** Swift's pressed toolbar button is live-only (glass `.interactive()`, opacity 0.6): it cannot be drawn headless, so the pressed picture shows Rust only.
- **Headless pictures have no glass**, so toolbar glyphs draw in the dimmer rest ink; in the live window the glass makes them full ink as in Swift.

## 4. Pictures (Swift left, Rust right, same size, light and dark)

In `findings/mac5/` (made by `findings/mac5/pairs.py`; Swift pictures by `CastleUIRender`, Rust by `colima_desk --features pictures --shoot`): `sidebar-*.png`,
`containers-toolbar-rows-*.png`, `detail-pane-*.png`, `sheet-*.png`, `toolbar-buttons-*.png` (rest | Rust rest | Rust pressed), `menubar-menu-*.png`, `machines-*.png`, `monitor-*.png`, `images-*.png`, `pods-*.png`, each `-light` and `-dark`.

## 5. Speed

`cargo run -p colima_desk --features pictures --example symbol_pacing` (headless `Window::draw`, scale 2, macOS 27, this Mac, debug build): a 40-icon page drew cold (cache empty, every symbol drawn by AppKit) in 7.26 ms, and a 600-frame scroll over 200 rows of 5 icons had a slowest frame of 7.30 ms with 0 frames over 17 ms. `--lucide` runs the same page with the SVG fallback for comparison. Warm frames only look up the cache (one `Arc<RenderImage>` per symbol and colour; a monochrome symbol keeps one coverage mask and is tinted per colour).

## 6. Linux unchanged

`findings/mac5/linux-unchanged.sh <base castle_render> <new castle_render>` renders every page in the `busy-20`, `empty` and `error` worlds (light and dark, scale 1) and 27 containers states with the picture tool built from the base commit (4f9c18e) and with this branch's. Neither installs a symbol provider, which is the Linux situation. Result: 110 pictures in each run, all with the same bytes, except the Monitor page, whose live charts change between two runs of the same binary: there the chart plots (y 110-230, no icon) are masked and the rest is identical.
