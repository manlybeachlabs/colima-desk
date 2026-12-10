//! Colours. Port of `Palette.resolve` (`Sources/CastleDesign/Theme.swift:57-106`) and `AccentTokens` (`Theme.swift:165-195`).
//! The 8-bit hex values are Swift's `pick(light, dark, ic:, icDark:)` arguments; where Swift computes a value (the accent and the
//! three colours derived from it) `accent` below runs the same search and a test proves the constants equal its output.

/// Light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Appearance {
    Light,
    Dark,
}

impl Appearance {
    pub fn is_dark(self) -> bool {
        self == Appearance::Dark
    }
}

/// An sRGB colour with alpha: `hex` is 0xRRGGBB, `alpha` is 0...1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub hex: u32,
    pub alpha: f32,
}

impl Rgba {
    pub const fn new(hex: u32, alpha: f32) -> Self {
        Self { hex, alpha }
    }
    pub fn red(self) -> u8 {
        ((self.hex >> 16) & 0xFF) as u8
    }
    pub fn green(self) -> u8 {
        ((self.hex >> 8) & 0xFF) as u8
    }
    pub fn blue(self) -> u8 {
        (self.hex & 0xFF) as u8
    }
    pub fn to_f32(self) -> [f32; 4] {
        [
            self.red() as f32 / 255.0,
            self.green() as f32 / 255.0,
            self.blue() as f32 / 255.0,
            self.alpha,
        ]
    }
    /// `#RRGGBB`, or `#RRGGBB @ 45%` when not opaque; fully clear is `clear`.
    pub fn describe(self) -> String {
        if self.alpha == 0.0 {
            "clear".to_string()
        } else if (self.alpha - 1.0).abs() < f32::EPSILON {
            format!("#{:06X}", self.hex)
        } else {
            format!(
                "#{:06X} @ {}%",
                self.hex,
                (self.alpha * 1000.0).round() / 10.0
            )
        }
    }
}

const fn solid(hex: u32) -> Rgba {
    Rgba::new(hex, 1.0)
}
const fn alpha(hex: u32, a: f32) -> Rgba {
    Rgba::new(hex, a)
}
const CLEAR: Rgba = Rgba::new(0x000000, 0.0);

/// One semantic colour: light, dark, and each under Increase Contrast.
#[derive(Clone, Copy, Debug)]
pub struct ColorToken {
    /// The Swift name (`Palette.<swift>`), or `Rust-side` names that the Swift app leaves to the system.
    pub swift: &'static str,
    /// The Rust name (the const in this module).
    pub rust: &'static str,
    pub light: Rgba,
    pub dark: Rgba,
    pub light_contrast: Rgba,
    pub dark_contrast: Rgba,
}

impl ColorToken {
    /// Same value under Increase Contrast.
    const fn new(swift: &'static str, rust: &'static str, light: Rgba, dark: Rgba) -> Self {
        Self {
            swift,
            rust,
            light,
            dark,
            light_contrast: light,
            dark_contrast: dark,
        }
    }
    /// Different values under Increase Contrast.
    const fn ic(mut self, light: Rgba, dark: Rgba) -> Self {
        self.light_contrast = light;
        self.dark_contrast = dark;
        self
    }

    pub fn value(&self, appearance: Appearance, increased_contrast: bool) -> Rgba {
        match (appearance, increased_contrast) {
            (Appearance::Light, false) => self.light,
            (Appearance::Dark, false) => self.dark,
            (Appearance::Light, true) => self.light_contrast,
            (Appearance::Dark, true) => self.dark_contrast,
        }
    }

    pub fn get(&self, appearance: Appearance) -> Rgba {
        self.value(appearance, false)
    }
}

// ----- surfaces -----------------------------------------------------------------------------------------------------------------

/// The page behind a list or a detail (`pageColor`, `Theme.swift:67`).
pub const PAGE: ColorToken = ColorToken::new("page", "PAGE", solid(0xF3F3F6), solid(0x161618));
/// A card, a group (`cardColor`, `Theme.swift:68`); `bg` is the same.
pub const CARD: ColorToken = ColorToken::new("card", "CARD", solid(0xFFFFFF), solid(0x222225));
/// `card2`, `bg2` and `sidebar` (`Theme.swift:91-92`).
pub const CARD2: ColorToken = ColorToken::new("card2", "CARD2", solid(0xF7F7FA), solid(0x2A2A2E));
/// `bg3` (`Theme.swift:91`).
pub const BG3: ColorToken = ColorToken::new("bg3", "BG3", solid(0xE8E8EA), solid(0x3F3F42));
/// The window behind the sidebar (`win`, `Theme.swift:91`).
pub const WIN: ColorToken = ColorToken::new("win", "WIN", solid(0xECECF0), solid(0x1B1B1E));
/// The sidebar panel (`sidebar`, `Theme.swift:92`).
pub const SIDEBAR: ColorToken =
    ColorToken::new("sidebar", "SIDEBAR", solid(0xF7F7FA), solid(0x2A2A2E));
/// A control's fill, a switch's knob (`control`, `Theme.swift:92`).
pub const CONTROL: ColorToken =
    ColorToken::new("control", "CONTROL", solid(0xFFFFFF), solid(0x3A3A3E));
/// The chosen side of a segmented choice (`segmentChosen`, `Theme.swift:92`).
pub const SEGMENT_CHOSEN: ColorToken = ColorToken::new(
    "segmentChosen",
    "SEGMENT_CHOSEN",
    solid(0xFFFFFF),
    solid(0x68686E),
)
.ic(solid(0xFFFFFF), solid(0x6E6E74));
/// A sheet's fill (`sheet`, `Theme.swift:100`).
pub const SHEET: ColorToken = ColorToken::new("sheet", "SHEET", solid(0xF3F3F6), solid(0x2A2B30))
    .ic(solid(0xF3F3F6), solid(0x2E2F34));
/// A card inside a sheet (`sheetCard`, `Theme.swift:101`).
pub const SHEET_CARD: ColorToken =
    ColorToken::new("sheetCard", "SHEET_CARD", solid(0xFFFFFF), solid(0x35363B))
        .ic(solid(0xFFFFFF), solid(0x3A3B40));
/// The hairline at a sheet's edge (`sheetEdge`, `Theme.swift:102`).
pub const SHEET_EDGE: ColorToken =
    ColorToken::new("sheetEdge", "SHEET_EDGE", CLEAR, alpha(0xFFFFFF, 0.12))
        .ic(alpha(0x000000, 0.45), alpha(0xFFFFFF, 0.5));
/// A menu or popover's fill. Rust-side: the system draws these in Swift. Light is the card, dark is the sheet.
pub const POPOVER: ColorToken = ColorToken::new(
    "Rust-side popover",
    "POPOVER",
    solid(0xFFFFFF),
    solid(0x2A2B30),
)
.ic(solid(0xFFFFFF), solid(0x2E2F34));
/// The scrim behind a sheet (`scrim`, `Theme.swift:98`).
pub const SCRIM: ColorToken = ColorToken::new(
    "scrim",
    "SCRIM",
    alpha(0x14141E, 0.22),
    alpha(0x000000, 0.40),
);

// ----- glass (the navigation layer; opaque here, as in a Swift offscreen render) -------------------------------------------------

/// Glass over the page, translucent: light rgba(255,255,255,.56), dark rgba(58,58,64,.52); under Increase Contrast it is the opaque
/// grey (`Theme.swift:70-72`).
pub const GLASS: ColorToken = ColorToken::new(
    "glass",
    "GLASS",
    alpha(0xFFFFFF, 0.56),
    alpha(0x3A3A40, 0.52),
)
.ic(solid(0xF2F2F6), solid(0x1D1D20));
/// The same glass drawn opaque (Reduce Transparency, or nothing can blur): `opaqueGlass` (`Theme.swift:70`).
pub const GLASS_OPAQUE: ColorToken = ColorToken::new(
    "glass (opaque)",
    "GLASS_OPAQUE",
    solid(0xE4E4EA),
    solid(0x303034),
)
.ic(solid(0xF2F2F6), solid(0x1D1D20));
/// The rim of glass (`Theme.swift:75-77`): a hairline; under Increase Contrast the text colour, 1.5 pt wide.
pub const GLASS_RIM: ColorToken = ColorToken::new(
    "glassRim",
    "GLASS_RIM",
    alpha(0xFFFFFF, 0.75),
    alpha(0xFFFFFF, 0.20),
)
.ic(solid(0x1D1D1F), solid(0xF5F5F7));
/// The rim of opaque glass under Reduce Transparency (`Theme.swift:76`).
pub const GLASS_RIM_OPAQUE: ColorToken = ColorToken::new(
    "glassRim (reduce transparency)",
    "GLASS_RIM_OPAQUE",
    alpha(0x000000, 0.18),
    alpha(0xFFFFFF, 0.20),
)
.ic(solid(0x1D1D1F), solid(0xF5F5F7));

// ----- ink ----------------------------------------------------------------------------------------------------------------------

pub const TEXT: ColorToken = ColorToken::new("text", "TEXT", solid(0x1D1D1F), solid(0xF5F5F7));
pub const TEXT2: ColorToken = ColorToken::new("text2", "TEXT2", solid(0x5C5C63), solid(0xA9A9B1))
    .ic(solid(0x3D3D43), solid(0xD0D0D6));
pub const TEXT3: ColorToken = ColorToken::new("text3", "TEXT3", solid(0x8A8A91), solid(0x7D7D86))
    .ic(solid(0x4D4D54), solid(0xC0C0C8));

// ----- lines and fills ------------------------------------------------------------------------------------------------------------

/// A hairline, and the card's ring (`sep`, `cardRing`; `Theme.swift:79`).
pub const SEP: ColorToken =
    ColorToken::new("sep", "SEP", alpha(0x000000, 0.09), alpha(0xFFFFFF, 0.10))
        .ic(alpha(0x000000, 0.45), alpha(0xFFFFFF, 0.50));
/// `sepStrong` (`Theme.swift:80`).
pub const SEP_STRONG: ColorToken = ColorToken::new(
    "sepStrong",
    "SEP_STRONG",
    alpha(0x000000, 0.16),
    alpha(0xFFFFFF, 0.20),
)
.ic(alpha(0x000000, 0.70), alpha(0xFFFFFF, 0.80));
/// `fill`: a secondary button, a field, a segmented track (`Theme.swift:95`).
pub const FILL: ColorToken =
    ColorToken::new("fill", "FILL", alpha(0x787880, 0.12), alpha(0x787880, 0.24))
        .ic(alpha(0x787880, 0.22), alpha(0x787880, 0.22));
/// `fill2`: a pressed or strong fill (`Theme.swift:95`).
pub const FILL2: ColorToken = ColorToken::new(
    "fill2",
    "FILL2",
    alpha(0x787880, 0.20),
    alpha(0x787880, 0.34),
);
/// `hover` (`Theme.swift:96`).
pub const HOVER: ColorToken = ColorToken::new(
    "hover",
    "HOVER",
    alpha(0x787880, 0.10),
    alpha(0x787880, 0.18),
);
/// `rowHover`: a row under the pointer, 5 percent of the text colour (`Theme.swift:83`).
pub const ROW_HOVER: ColorToken = ColorToken::new(
    "rowHover",
    "ROW_HOVER",
    alpha(0x1D1D1F, 0.05),
    alpha(0xF5F5F7, 0.05),
);
/// `listSelected`: the grey selected row of a list page, 9 percent of the text colour (`Theme.swift:83`).
pub const LIST_SELECTED: ColorToken = ColorToken::new(
    "listSelected",
    "LIST_SELECTED",
    alpha(0x1D1D1F, 0.09),
    alpha(0xF5F5F7, 0.09),
);
/// `rowSelectedOutline`: clear, the accent under Increase Contrast (`Theme.swift:83`).
pub const ROW_SELECTED_OUTLINE: ColorToken =
    ColorToken::new("rowSelectedOutline", "ROW_SELECTED_OUTLINE", CLEAR, CLEAR)
        .ic(solid(0x126150), solid(0x3CC4A4));
/// `rowSelected`: the accent wash, none under Increase Contrast (`Theme.swift:83`).
pub const ROW_SELECTED: ColorToken = ColorToken::new(
    "rowSelected",
    "ROW_SELECTED",
    alpha(0x1FA88A, 0.13),
    alpha(0x3CC4A4, 0.22),
)
.ic(CLEAR, CLEAR);

// ----- the accent ---------------------------------------------------------------------------------------------------------------

/// `accent`: `Brand.accent` (`Theme.swift:133-134`), darker under Increase Contrast in light (`Theme.swift:177`).
pub const ACCENT: ColorToken =
    ColorToken::new("accent", "ACCENT", solid(0x1FA88A), solid(0x3CC4A4))
        .ic(solid(0x126150), solid(0x3CC4A4));
/// `accentSoft`: the brand at 13 percent in light, 22 in dark (`Theme.swift:178`).
pub const ACCENT_SOFT: ColorToken = ColorToken::new(
    "accentSoft",
    "ACCENT_SOFT",
    alpha(0x1FA88A, 0.13),
    alpha(0x3CC4A4, 0.22),
);
/// `accentFill`: the brand darkened until white text has 4.5:1 (7:1 under Increase Contrast) (`Theme.swift:174`).
pub const ACCENT_FILL: ColorToken = ColorToken::new(
    "accentFill",
    "ACCENT_FILL",
    solid(0x18836C),
    solid(0x28816C),
)
.ic(solid(0x126150), solid(0x1E6252));
/// `link`: darkened (lightened in dark) until it has 4.5:1 on a card (`Theme.swift:176`).
pub const LINK: ColorToken = ColorToken::new("link", "LINK", solid(0x18836C), solid(0x3CC4A4))
    .ic(solid(0x126150), solid(0x3CC4A4));
/// `accentInk`: the label on a prominent fill: white (`Theme.swift:84`).
pub const ACCENT_INK: ColorToken =
    ColorToken::new("accentInk", "ACCENT_INK", solid(0xFFFFFF), solid(0xFFFFFF));
/// Text selection in a field. Rust-side: AppKit draws it in Swift. The accent at 30 percent.
pub const TEXT_SELECTION: ColorToken = ColorToken::new(
    "Rust-side text selection",
    "TEXT_SELECTION",
    alpha(0x1FA88A, 0.30),
    alpha(0x3CC4A4, 0.40),
)
.ic(alpha(0x126150, 0.35), alpha(0x3CC4A4, 0.50));

// ----- states -------------------------------------------------------------------------------------------------------------------

pub const GREEN: ColorToken = ColorToken::new("green", "GREEN", solid(0x1D9A45), solid(0x35D062))
    .ic(solid(0x0B6B2A), solid(0x5FE083));
pub const ORANGE: ColorToken =
    ColorToken::new("orange", "ORANGE", solid(0xC06800), solid(0xFFA31A))
        .ic(solid(0x8A4400), solid(0xFFB340));
pub const RED: ColorToken = ColorToken::new("red", "RED", solid(0xD4372C), solid(0xFF6259))
    .ic(solid(0xA8140A), solid(0xFF8A82));
pub const GRAY: ColorToken = ColorToken::new("gray", "GRAY", solid(0x8E8E93), solid(0x8E8E93));
pub const GREEN_INK: ColorToken =
    ColorToken::new("greenInk", "GREEN_INK", solid(0x17753A), solid(0x35D062))
        .ic(solid(0x0B6B2A), solid(0x5FE083));
pub const ORANGE_INK: ColorToken =
    ColorToken::new("orangeInk", "ORANGE_INK", solid(0x8F4C00), solid(0xFFA31A))
        .ic(solid(0x6E3600), solid(0xFFB340));
pub const RED_INK: ColorToken =
    ColorToken::new("redInk", "RED_INK", solid(0xC42F24), solid(0xFF7D75))
        .ic(solid(0xA8140A), solid(0xFF8A82));
/// `rowRedInk`: the line under a row that has a problem (`Theme.swift:83`).
pub const ROW_RED_INK: ColorToken =
    ColorToken::new("rowRedInk", "ROW_RED_INK", solid(0xB0261B), solid(0xFF8A82))
        .ic(solid(0xA8140A), solid(0xFF8A82));
pub const GREEN_BG: ColorToken = ColorToken::new(
    "greenBg",
    "GREEN_BG",
    alpha(0x1D9A45, 0.12),
    alpha(0x35D062, 0.16),
);
pub const ORANGE_BG: ColorToken = ColorToken::new(
    "orangeBg",
    "ORANGE_BG",
    alpha(0xC06800, 0.12),
    alpha(0xFFA31A, 0.16),
);
pub const RED_BG: ColorToken = ColorToken::new(
    "redBg",
    "RED_BG",
    alpha(0xD4372C, 0.11),
    alpha(0xFF6259, 0.16),
);
/// The count on a sidebar row: a red capsule with white digits (`Navigation.swift:14`, `Color.hex(0xd93025)`).
pub const SIDEBAR_BADGE: ColorToken = ColorToken::new(
    "(sidebar badge)",
    "SIDEBAR_BADGE",
    solid(0xD93025),
    solid(0xD93025),
);

/// Every colour token, in the order of `Theme.swift`.
pub const ALL: &[&ColorToken] = &[
    &PAGE,
    &CARD,
    &CARD2,
    &BG3,
    &WIN,
    &SIDEBAR,
    &CONTROL,
    &SEGMENT_CHOSEN,
    &SHEET,
    &SHEET_CARD,
    &SHEET_EDGE,
    &POPOVER,
    &SCRIM,
    &GLASS,
    &GLASS_OPAQUE,
    &GLASS_RIM,
    &GLASS_RIM_OPAQUE,
    &TEXT,
    &TEXT2,
    &TEXT3,
    &SEP,
    &SEP_STRONG,
    &FILL,
    &FILL2,
    &HOVER,
    &ROW_HOVER,
    &LIST_SELECTED,
    &ROW_SELECTED_OUTLINE,
    &ROW_SELECTED,
    &ACCENT,
    &ACCENT_SOFT,
    &ACCENT_FILL,
    &LINK,
    &ACCENT_INK,
    &TEXT_SELECTION,
    &GREEN,
    &ORANGE,
    &RED,
    &GRAY,
    &GREEN_INK,
    &ORANGE_INK,
    &RED_INK,
    &ROW_RED_INK,
    &GREEN_BG,
    &ORANGE_BG,
    &RED_BG,
    &SIDEBAR_BADGE,
];

/// A state colour role (`Tone`, `Theme.swift:119`): the colour, the ink and the soft background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Green,
    Accent,
    Gray,
    Orange,
    Red,
}

impl Tone {
    pub const ALL: [Tone; 5] = [
        Tone::Green,
        Tone::Accent,
        Tone::Gray,
        Tone::Orange,
        Tone::Red,
    ];
    /// `Palette.color(_:)` (`Theme.swift:108`).
    pub fn color(self) -> &'static ColorToken {
        match self {
            Tone::Green => &GREEN,
            Tone::Accent => &ACCENT,
            Tone::Gray => &GRAY,
            Tone::Orange => &ORANGE,
            Tone::Red => &RED,
        }
    }
    /// `Palette.ink(_:)` (`Theme.swift:118`).
    pub fn ink(self) -> &'static ColorToken {
        match self {
            Tone::Green => &GREEN_INK,
            Tone::Accent => &LINK,
            Tone::Gray => &TEXT2,
            Tone::Orange => &ORANGE_INK,
            Tone::Red => &RED_INK,
        }
    }
    /// The wash of a badge or notice (`Badge`, `Components.swift:21-27`).
    pub fn soft(self) -> &'static ColorToken {
        match self {
            Tone::Green => &GREEN_BG,
            Tone::Accent => &ACCENT_SOFT,
            Tone::Gray => &FILL,
            Tone::Orange => &ORANGE_BG,
            Tone::Red => &RED_BG,
        }
    }
}

/// The accent search of `AccentTokens.resolve` (`Theme.swift:165-195`), in the same 0.02 steps, so the constants above can be proved.
pub mod accent {
    /// sRGB components 0 to 1.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Rgb(pub f64, pub f64, pub f64);

    impl Rgb {
        pub fn from_hex(hex: u32) -> Self {
            Rgb(
                ((hex >> 16) & 0xFF) as f64 / 255.0,
                ((hex >> 8) & 0xFF) as f64 / 255.0,
                (hex & 0xFF) as f64 / 255.0,
            )
        }
        /// Rounded to the 8-bit value a colour is drawn at.
        pub fn to_hex(self) -> u32 {
            let c = |v: f64| (v * 255.0).round() as u32;
            (c(self.0) << 16) | (c(self.1) << 8) | c(self.2)
        }
        /// WCAG relative luminance (`RGB.luminance`, `Theme.swift:144`).
        pub fn luminance(self) -> f64 {
            let lin = |v: f64| {
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(self.0) + 0.7152 * lin(self.1) + 0.0722 * lin(self.2)
        }
        pub fn contrast(self, other: Rgb) -> f64 {
            let (a, b) = (self.luminance(), other.luminance());
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        }
        fn mixed(self, t: Rgb, k: f64) -> Rgb {
            Rgb(
                self.0 + (t.0 - self.0) * k,
                self.1 + (t.1 - self.1) * k,
                self.2 + (t.2 - self.2) * k,
            )
        }
    }

    const WHITE: Rgb = Rgb(1.0, 1.0, 1.0);
    const BLACK: Rgb = Rgb(0.0, 0.0, 0.0);

    fn toward(start: Rgb, target: Rgb, holds: impl Fn(Rgb) -> bool) -> Rgb {
        let mut amount = 0.0;
        let mut value = start;
        while !holds(value) && amount < 1.0 {
            amount += 0.02;
            value = start.mixed(target, amount);
        }
        value
    }

    /// The accent and the colours made from it, as 8-bit hex.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Set {
        pub accent: u32,
        pub fill: u32,
        pub link: u32,
    }

    pub const BRAND_LIGHT: u32 = 0x1FA88A;
    pub const BRAND_DARK: u32 = 0x3CC4A4;

    /// `AccentTokens.resolve(brand:dark:increaseContrast:)`; the card the ratios are measured on is #FFFFFF in light, #222225 in dark.
    pub fn resolve(brand: u32, dark: bool, increase_contrast: bool) -> Set {
        let brand = Rgb::from_hex(brand);
        let card = Rgb::from_hex(if dark { 0x222225 } else { 0xFFFFFF });
        let need = if increase_contrast { 7.0 } else { 4.5 };
        let fill = toward(brand, BLACK, |v| v.contrast(WHITE) >= need);
        let link = if dark {
            toward(brand, WHITE, |v| v.contrast(card) >= need)
        } else {
            toward(brand, BLACK, |v| v.contrast(card) >= need)
        };
        let accent = if increase_contrast {
            if dark {
                toward(brand, WHITE, |v| v.contrast(card) >= 7.0)
            } else {
                toward(brand, BLACK, |v| v.contrast(card) >= 7.0)
            }
        } else {
            brand
        };
        Set {
            accent: accent.to_hex(),
            fill: fill.to_hex(),
            link: link.to_hex(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_accent_constants_are_what_swift_computes() {
        for dark in [false, true] {
            for ic in [false, true] {
                let a = if dark {
                    Appearance::Dark
                } else {
                    Appearance::Light
                };
                let set = accent::resolve(
                    if dark {
                        accent::BRAND_DARK
                    } else {
                        accent::BRAND_LIGHT
                    },
                    dark,
                    ic,
                );
                assert_eq!(
                    ACCENT.value(a, ic).hex,
                    set.accent,
                    "accent dark={dark} ic={ic}"
                );
                assert_eq!(
                    ACCENT_FILL.value(a, ic).hex,
                    set.fill,
                    "fill dark={dark} ic={ic}"
                );
                assert_eq!(LINK.value(a, ic).hex, set.link, "link dark={dark} ic={ic}");
            }
        }
    }

    #[test]
    fn contrast_holds() {
        let white = accent::Rgb(1.0, 1.0, 1.0);
        for (dark, ic) in [(false, false), (false, true), (true, false), (true, true)] {
            let a = if dark {
                Appearance::Dark
            } else {
                Appearance::Light
            };
            let need = if ic { 7.0 } else { 4.5 };
            assert!(
                accent::Rgb::from_hex(ACCENT_FILL.value(a, ic).hex).contrast(white) >= need - 0.05,
                "fill dark={dark} ic={ic}"
            );
            let card = accent::Rgb::from_hex(CARD.get(a).hex);
            assert!(
                accent::Rgb::from_hex(LINK.value(a, ic).hex).contrast(card) >= need - 0.05,
                "link dark={dark} ic={ic}"
            );
        }
    }

    #[test]
    fn increase_contrast_text_is_stronger() {
        for t in [&TEXT2, &TEXT3] {
            let l = accent::Rgb::from_hex(CARD.light.hex);
            assert!(
                accent::Rgb::from_hex(t.light_contrast.hex).contrast(l)
                    > accent::Rgb::from_hex(t.light.hex).contrast(l)
            );
        }
    }
}
