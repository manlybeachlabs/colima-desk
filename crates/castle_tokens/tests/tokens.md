# Colima Desk tokens, written by hand from the Swift source

`tests/golden.rs` reads the tables below and compares every cell with `castle_tokens`. The Swift file and line is cited for every
value. `Sources/CastleDesign/Theme.swift` is `Theme.swift` here, `CastleScale.swift` and `Components.swift` likewise.
Colours are `#RRGGBB`, or `#RRGGBB @ n%` for alpha, or `clear`. The four colour columns are light, dark, light with Increase Contrast,
dark with Increase Contrast; a value that Swift gives no Increase Contrast twin repeats.

Derived values (`accent`, `accentFill`, `link`): Swift finds them with `AccentTokens.resolve` (Theme.swift:171-179) by moving the brand
toward black (toward white for a link in dark) in steps of 0.02 until the contrast ratio holds. The values below come from running the
same search in an independent Python port of that function, rounded to 8 bits; the Rust constants are separately checked against a
Rust port in `color.rs` tests.

## Colours

| name | light | dark | light (contrast) | dark (contrast) | Swift |
|---|---|---|---|---|---|
| page | #F3F3F6 | #161618 | #F3F3F6 | #161618 | Theme.swift:67 |
| card | #FFFFFF | #222225 | #FFFFFF | #222225 | Theme.swift:68 |
| card2 | #F7F7FA | #2A2A2E | #F7F7FA | #2A2A2E | Theme.swift:91 |
| bg3 | #E8E8EA | #3F3F42 | #E8E8EA | #3F3F42 | Theme.swift:91 |
| win | #ECECF0 | #1B1B1E | #ECECF0 | #1B1B1E | Theme.swift:91 |
| sidebar | #F7F7FA | #2A2A2E | #F7F7FA | #2A2A2E | Theme.swift:92 |
| control | #FFFFFF | #3A3A3E | #FFFFFF | #3A3A3E | Theme.swift:92 |
| segmentChosen | #FFFFFF | #68686E | #FFFFFF | #6E6E74 | Theme.swift:92 |
| sheet | #F3F3F6 | #2A2B30 | #F3F3F6 | #2E2F34 | Theme.swift:100 |
| sheetCard | #FFFFFF | #35363B | #FFFFFF | #3A3B40 | Theme.swift:101 |
| sheetEdge | clear | #FFFFFF @ 12% | #000000 @ 45% | #FFFFFF @ 50% | Theme.swift:102 |
| Rust-side popover | #FFFFFF | #2A2B30 | #FFFFFF | #2E2F34 | none: the system draws menus; light is `card`, dark is `sheet` |
| scrim | #14141E @ 22% | #000000 @ 40% | #14141E @ 22% | #000000 @ 40% | Theme.swift:98 |
| glass | #FFFFFF @ 56% | #3A3A40 @ 52% | #F2F2F6 | #1D1D20 | Theme.swift:70, 72 |
| glass (opaque) | #E4E4EA | #303034 | #F2F2F6 | #1D1D20 | Theme.swift:70 |
| glassRim | #FFFFFF @ 75% | #FFFFFF @ 20% | #1D1D1F | #F5F5F7 | Theme.swift:75-77 |
| glassRim (reduce transparency) | #000000 @ 18% | #FFFFFF @ 20% | #1D1D1F | #F5F5F7 | Theme.swift:76 |
| text | #1D1D1F | #F5F5F7 | #1D1D1F | #F5F5F7 | Theme.swift:69 |
| text2 | #5C5C63 | #A9A9B1 | #3D3D43 | #D0D0D6 | Theme.swift:78 |
| text3 | #8A8A91 | #7D7D86 | #4D4D54 | #C0C0C8 | Theme.swift:93 |
| sep | #000000 @ 9% | #FFFFFF @ 10% | #000000 @ 45% | #FFFFFF @ 50% | Theme.swift:79 |
| sepStrong | #000000 @ 16% | #FFFFFF @ 20% | #000000 @ 70% | #FFFFFF @ 80% | Theme.swift:80 |
| fill | #787880 @ 12% | #787880 @ 24% | #787880 @ 22% | #787880 @ 22% | Theme.swift:95 |
| fill2 | #787880 @ 20% | #787880 @ 34% | #787880 @ 20% | #787880 @ 34% | Theme.swift:95 |
| hover | #787880 @ 10% | #787880 @ 18% | #787880 @ 10% | #787880 @ 18% | Theme.swift:96 |
| rowHover | #1D1D1F @ 5% | #F5F5F7 @ 5% | #1D1D1F @ 5% | #F5F5F7 @ 5% | Theme.swift:83 |
| listSelected | #1D1D1F @ 9% | #F5F5F7 @ 9% | #1D1D1F @ 9% | #F5F5F7 @ 9% | Theme.swift:83 |
| rowSelectedOutline | clear | clear | #126150 | #3CC4A4 | Theme.swift:83 (the accent under Increase Contrast) |
| rowSelected | #1FA88A @ 13% | #3CC4A4 @ 22% | clear | clear | Theme.swift:83 (accent soft; none under Increase Contrast) |
| accent | #1FA88A | #3CC4A4 | #126150 | #3CC4A4 | Theme.swift:133-134, 177 |
| accentSoft | #1FA88A @ 13% | #3CC4A4 @ 22% | #1FA88A @ 13% | #3CC4A4 @ 22% | Theme.swift:178 |
| accentFill | #18836C | #28816C | #126150 | #1E6252 | Theme.swift:174 |
| link | #18836C | #3CC4A4 | #126150 | #3CC4A4 | Theme.swift:176 |
| accentInk | #FFFFFF | #FFFFFF | #FFFFFF | #FFFFFF | Theme.swift:84 (`.white`) |
| Rust-side text selection | #1FA88A @ 30% | #3CC4A4 @ 40% | #126150 @ 35% | #3CC4A4 @ 50% | none: AppKit draws the selection; the accent at 30 to 50 percent |
| green | #1D9A45 | #35D062 | #0B6B2A | #5FE083 | Theme.swift:85 |
| orange | #C06800 | #FFA31A | #8A4400 | #FFB340 | Theme.swift:85 |
| red | #D4372C | #FF6259 | #A8140A | #FF8A82 | Theme.swift:86 |
| gray | #8E8E93 | #8E8E93 | #8E8E93 | #8E8E93 | Theme.swift:86 |
| greenInk | #17753A | #35D062 | #0B6B2A | #5FE083 | Theme.swift:87 |
| orangeInk | #8F4C00 | #FFA31A | #6E3600 | #FFB340 | Theme.swift:87 |
| redInk | #C42F24 | #FF7D75 | #A8140A | #FF8A82 | Theme.swift:88 |
| rowRedInk | #B0261B | #FF8A82 | #A8140A | #FF8A82 | Theme.swift:83 |
| greenBg | #1D9A45 @ 12% | #35D062 @ 16% | #1D9A45 @ 12% | #35D062 @ 16% | Theme.swift:89 |
| orangeBg | #C06800 @ 12% | #FFA31A @ 16% | #C06800 @ 12% | #FFA31A @ 16% | Theme.swift:89 |
| redBg | #D4372C @ 11% | #FF6259 @ 16% | #D4372C @ 11% | #FF6259 @ 16% | Theme.swift:90 |
| (sidebar badge) | #D93025 | #D93025 | #D93025 | #D93025 | Navigation.swift:14 |

## Type

Six sizes, smallest first (CastleScale.swift:9-21): caption 11, body 13, callout 15, stateWord 19, title 20, largeTitle 28. Weights
(CastleScale.swift:6): 400 body, 500 labels and row names, 600 titles and primary buttons; the state word is medium
(CastleScale.swift:17). Caption semibold: Components.swift:29, :212. Body semibold: Components.swift:132 (primary buttons).

| style | size | weight | Swift |
|---|---|---|---|
| caption | 11 | 400 | CastleScale.swift:9 |
| caption, semibold | 11 | 600 | Components.swift:29 |
| body | 13 | 400 | CastleScale.swift:11 |
| body, medium | 13 | 500 | Components.swift:131 |
| body, semibold | 13 | 600 | Components.swift:132 |
| callout | 15 | 400 | CastleScale.swift:13 |
| callout, semibold | 15 | 600 | none: callout in a semibold title is the sheet's 15 pt lead (docs/design-system.md, Sheets) |
| stateWord, medium | 19 | 500 | CastleScale.swift:16 |
| title, semibold | 20 | 600 | CastleScale.swift:18, Page.swift:38 |
| largeTitle | 28 | 400 | CastleScale.swift:20 |
| (monospaced) | 12 | 400 | Rust-side: Swift uses the system monospaced font |

## Radii

| radius | points | Swift |
|---|---|---|
| (none) | 0 | |
| control | 8 | CastleScale.swift:58 |
| card | 14 | CastleScale.swift:60 |
| container | 22 | CastleScale.swift:62 |
| system | 26 | CastleScale.swift:64 |

## Spacing

| space | points | Swift |
|---|---|---|
| xs | 4 | CastleScale.swift:85 |
| s | 8 | CastleScale.swift:86 |
| m | 12 | CastleScale.swift:87 |
| l | 16 | CastleScale.swift:88 |
| xl | 24 | CastleScale.swift:89 |
| xxl | 32 | CastleScale.swift:90 |

## Component sizes

| size | points | Swift |
|---|---|---|
| controlHeight | 30 | CastleScale.swift:95 |
| primaryHeight | 36 | CastleScale.swift:96 |
| rowMinHeight | 40 | CastleScale.swift:97 |
| roundAction | 40 | CastleScale.swift:98 |
| pageMargin | 24 | CastleScale.swift:99 |
| narrowPageMargin | 16 | CastleScale.swift:100 |
| groupPadding | 16 | CastleScale.swift:101 |
| sheetPadding | 24 | CastleScale.swift:102 |
| gapBetweenGroups | 16 | CastleScale.swift:103 |
| sheet footer button | 24 | docs/design-system.md (Sheets), Components.swift:88 |
| sheet width | 470 | docs/design-system.md (Sheets) |
| tab or segment height | 26 | Components.swift:267, Navigation.swift:183 |
| badge height | 20 | Components.swift:32 |
| empty-state tile | 44 | Page.swift:108 |
| status shape, row | 14 | Components.swift:435 |
| status shape, head | 16 | Components.swift:433 |
| disabled opacity (percent) | 45 | Components.swift:106 |
| pressed scale (percent) | 97 | Components.swift:107 |

## Shadows

| surface | light | dark | Swift |
|---|---|---|---|
| segment | 0.18/1.5/0.5 | 0.18/1.5/0.5 | Components.swift:269 (black at 0.18, blur 1.5, y 0.5) |

The page, the card (a hairline and no shadow, Components.swift:185-188), the menu, the popover and the sheet have no Swift value of their
own (the system draws them); the Rust-side layers are in `shadow.rs` and listed in the printed table.

## Motion

| animation | seconds | Swift |
|---|---|---|
| easeOut | 0.15 | Page.swift:81 |
| loop | 1.1 | Components.swift:72, :411 |
