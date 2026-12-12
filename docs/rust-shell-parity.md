# The Rust window shell beside the Swift app (job u1b, round 2)

Every `shell.*` surface of the Swift 0.2.3 pictures (`refs/swift-0.2.3/index.json`, `rust_page: shell`), light and dark, at 1040 x 680
(1 pt = 1 px), against the Rust shell drawn by `castle_render`. Spec: `spec-shell.md`, `spec-docker-target.md`; cases: `test-cases-shell.md`.

## How the sheet is made

```sh
cargo build -p castle_render --features pictures
# one folder per Swift surface name: tmp/snaps/shell.<surface>/<world>-<light|dark>-1040x680.png, for example
castle_render --page containers --state picker-other-app --world busy-20 --appearance both --size 1040x680 --scale 1 --out tmp/raw/picker-other-app
python3 Scripts/sheet/build-rs.py --refs <ops>/refs/swift-0.2.3      # tmp/sheet-rs/index.html: 44 Rust pictures, 44 with a Swift picture
```

The states are `desk_ui::shell::STATES`: `chip-open`/`picker-open`, `picker-other-app`, `picker-differs-open`, `picker-creating`, `chip-same`,
`chip-other-app`, `chip-waiting`, `many-machines`, `long-name`, `badges`, `sidebar-hidden`, `toast`, `unreachable`, `loading`, `targets-failed`.
The pages show their placeholder (page jobs replace it), so the page area differs by design; the comparison is the shell: sidebar, toolbar,
picker, chips, badges, toast.

## What matches (measured on the pictures)

| Part | Swift | Rust |
|---|---|---|
| Sidebar | 168 + 1 separator | 169 |
| Row | 30 high, 32 pitch, x 8 to 160, icon centre 26, text at 44 | same |
| Group label | 11 semibold, centre 71 under the 52 band, 36 between a row and the next label | same |
| Selection | `accentFill` (#18836C light, #28816C dark), white text and icon, coloured icons otherwise | same |
| Count badges | red capsule, white digits, at the row's right end: Containers (unhealthy), Pods (not running), Machines (error) | same; read from the clients |
| Foot | About above Settings, 32 pitch, 8 from the bottom | same |
| Toolbar | 52 high, page background, hairline under; title 13 semibold at x 188; subtitle line `target ▾ · docker chip · page words`; the page's round buttons at 376 (centre); a right-hand round button | same (slots: `PageEnv::toolbar`) |
| Picker | 380 wide at x 190, header "Show containers of", 32 pt rows, state words, check, "Use for docker", `>_ docker` tag, Not Colima row with [Use], New Machine…, Manage Machines…, failed and empty blocks | same |
| Docker chip | `>_ docker`; amber dot + `>_ work` / `>_ not Colima` / `>_ waiting`; popover sentence + [Use … for docker commands] / [Start …] | same, words from `spec-docker-target.md` |
| Toast | pill at the bottom centre, 3 s | same, 3 s by the clock |
| Shortcuts | the same page per number as `Commands.swift` (1 Containers … 9 Commands), comma Settings, ⌃⌘S fold, ⌘I new window | same on the Mac; `Ctrl+` on Linux (Connections takes 0; fold is Ctrl+B, since Ctrl+S is Save). On the Mac ⌘, opens Settings in its own window (below) |

## Difference list, every `shell.*` surface

"fixed" = it matched after this round; the rest says why it stays.

| Surface | Result |
|---|---|
| `shell.busy` | fixed: width, rows, selection colour, badge, toolbar, subtitle, round buttons. Stays: (a) the **Connections** group is new in 0.3, not in Swift. (b) The docker tag `>_ docker` shows because the Rust fake world knows its docker context; the Swift fake leaves it unknown (no chip). (c) The page area is the placeholder. |
| `shell.about` | fixed: the row has the title only, no subtitle, no buttons. Stays: page area. |
| `shell.settings` | fixed: the band keeps the toggle and no title or line (Swift `ownsToolbar` is false for Settings). Stays: page area. |
| `shell.badges` | fixed (state `badges`: 3, 12, 1 as the Swift picture). |
| `shell.kubernetes` | fixed: Pods and Services are not dimmed on a Colima machine (Swift opens them and says Kubernetes is off). Stays: the Connections group lists the cluster of the k8s-on world (new in 0.3). |
| `shell.loading` | fixed: "Loading…" in the label, Open in New Window off. |
| `shell.empty`, `shell.no-colima`, `shell.error` | fixed: the picker says "No machine yet…" with [New Machine…], or the failed block with the words, the way out and [Try Again], then Manage Machines…. Stays: (a) the fake `no-colima` world answers an empty list, not "Colima is not installed", so that picture shows the empty block (the code path is proved by `targets-failed` and the unit tests); (b) the error world's message is the fake's own words. |
| `shell.engine-off-none`, `…-krunkit-missing`, `…-no-colima` | not the shell's: these are the pages' engine-off states (each page's job); the shell's part, the toolbar, matches `shell.empty`. |
| `shell.picker-open`, `picker-same` | fixed: width, rows, words, divider, footer. Stays: the list is the fake world's machines; "Manage Machines…" becomes "Manage Connections…" when a host or cluster exists. |
| `shell.picker-differs`, `picker-differs-open` | fixed: `>_ default` chip with the amber dot, `>_ docker` tag on docker's machine, "Use for docker" slot. |
| `shell.picker-other-app`, `chip-other-app` | fixed: `>_ not Colima` chip, Not Colima row with [Use]. |
| `shell.picker-creating`, `chip-same` | fixed: `>_ docker` tag. Stays: the Rust fake has no machine being created, so `picker-creating` draws the same-machine chip, which is what the Swift picture shows too. |
| `shell.many-machines`, `long-name` | fixed: eleven machines in every state, row words, the long name cut with the page's count never cut, Machines badge from the machine in error. Stays: "Stopping" shows as "Starting" (a target has no stopping state). The Rust rows also offer "Use for docker" because the Rust fake knows docker's target. |
| `shell.sidebar-hidden` | fixed: toggle in the toolbar, title 15 after it, buttons at the same place. Mac: the toggle starts at x 101 when folded (after the traffic lights, the Swift window's 100). Linux: 16. |
| `shell.stopped-machine` | fixed: state `chip-waiting` (Volumes, stopped machine, `>_ waiting`). Stays: the all-stopped fake world's current context is not Colima's, so the plain page picture says "not Colima"; Swift's fake keeps the machine's context. |
| `shell.toast` | fixed. |

## Differences that apply everywhere

- **The sidebar toggle on the Mac**: with the sidebar open it sits at the right end of the sidebar's title band, 30 pt before the separator (the Swift
  window's gap: toggle at 100 to 138 of a 168 sidebar), on the traffic lights' line, and moves with the sidebar's width; folded it is after the
  traffic lights as in Swift. Linux keeps it beside the connection switcher.

- **Round buttons**: on the Mac 26 or later the kit puts the system's Liquid Glass under every toolbar round button, the toggle and the toolbar's
  tab capsule (`castle_kit::glass`, a native `NSGlassEffectView` that GPUI shows beneath its own content; `desk_platform::glass`), so the live Mac
  window matches the Swift one. The headless pictures, Linux and a Mac under Reduce Transparency or Increase Contrast keep the opaque disc
  (#E4E4EA light, #303034 dark; the Swift static render has no blur material either). Size: kit 36, Swift 38.
- **Icons**: the kit has Lucide glyphs, Swift uses SF Symbols. Networks (globe) and Services (nodes) are swapped to the closest; Pods
  (hexagon grid), Activity Monitor (gauge), Commands (boxed terminal) and Open in New Window (window with a plus: an arrow here) have no kit twin.
  New glyphs belong to the kit.
- **Fonts**: the text follows the desktop's UI font and size (Linux: GNOME `font-name`, else fontconfig `system-ui`; Ubuntu Sans 11 pt is 14.67 px, so text is drawn 1.13 times the design's 13); Inter, which the app carries, when the desktop names none; the system font (SF Pro) on the Mac, as Swift. Code stays in JetBrains Mono. `desk_platform::font` names the family per system; the headless pictures stay in Inter at the design's size unless `COLIMA_DESK_FONT` and `COLIMA_DESK_TEXT_SCALE` say otherwise.

## The Mac build: Settings window, menus, menu bar item

What the Mac does that Linux does not (cases `CASE-MAC-01` to `CASE-MAC-08`, [test-cases-mac.md](test-cases-mac.md)):

| Surface | Mac | Linux |
|---|---|---|
| Settings | a window of its own, fixed 650 x 640, the pane list on the left under the traffic lights; ⌘, (or the sidebar row, or the menu item) opens it or brings it forward, never a second one; the main window keeps its page | a page of the main window (the shell has one window); a run with the test id socket keeps the page on the Mac too, since the socket reads the main window only |
| Menu bar | Colima Desk, File (New Container…, Pull Image…, Import Image…, Prune Unused Images…, New Volume, Prune Unused Volumes…, New Network, Prune Unused Networks…, Open in New Window, Migrate from Docker Desktop…, Close Window), Edit, View, Machine, Container, Window, Help. A page's item is on when its page shows and the page can take it (a row selected that the command fits), else greyed: the shell puts a handler on its root only while it is on (`desk_ui::shell::page_menu`) | none |
| Check for Updates… | opens Settings > General > Updates with the check started (the card says what the build can do: a build with no update key says it does not update itself, as the Swift test copy does) | the same card, on the Settings page |
| Menu bar item | an `NSStatusItem` with the llama (`objc2`, `desk_platform::mac`), its menu rebuilt in place from the same menubar state the Linux tray draws, with the containers before the machines as the Swift app lists them; the llama is fainter when no machine runs. Closing the last window keeps the app running with no Dock icon; Open Colima Desk, or ⌘, / a machine's Open, brings the Dock icon and the window back | the Linux tray (StatusNotifierItem) |
| Toolbar subtitle (both) | `connection · engine · docker chip · count`: when the line has no room the chip goes first, then the connection's name, then the engine; the page's count stays whole, and when even the count is too wide it gives up its trailing `·` parts ("12 images · 3.5 GB" becomes "12 images") | the same |

Not on the Mac yet: Migrate from Docker Desktop… is in the menu and greyed (the Rust engine has no migration yet: MAC-004); the Swift app's Help items Show Logs and Copy Diagnostics.
