//! Type. Port of `CastleScale` (`CastleScale.swift:7-47`): six sizes; weights 400 body, 500 labels and row names, 600 titles and
//! primary buttons. The Swift app uses the system font; the Rust demo bundles Inter for text and JetBrains Mono for code (OFL-1.1),
//! so the same sizes draw on every system.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontFamily {
    /// Inter.
    Text,
    /// JetBrains Mono.
    Mono,
}

impl FontFamily {
    pub const fn name(self) -> &'static str {
        match self {
            FontFamily::Text => "Inter",
            FontFamily::Mono => "JetBrains Mono",
        }
    }
}

/// The six sizes by name (`CastleScale.Name`), each with the weights the design uses, plus mono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextStyle {
    /// 11: section labels, pills, the line under a row.
    Caption,
    /// 11, semibold: badges, group titles (`Components.swift:29`, `:212`).
    CaptionSemibold,
    /// 13: rows, buttons, the sidebar, sheet text.
    Body,
    /// 13, medium: labels and row names.
    BodyMedium,
    /// 13, semibold: primary buttons.
    BodySemibold,
    /// 15: a sheet's lead line, a card value.
    Callout,
    /// 15, semibold.
    CalloutSemibold,
    /// 19, medium: the state word of a page head.
    StateWord,
    /// 20, semibold: a sheet title, an error title, a page title.
    Title,
    /// 28: a welcome screen.
    LargeTitle,
    /// 12 mono: code, paths, hashes (Rust-side: Swift uses the system's monospaced font).
    Mono,
}

impl TextStyle {
    pub const ALL: [TextStyle; 11] = [
        TextStyle::Caption,
        TextStyle::CaptionSemibold,
        TextStyle::Body,
        TextStyle::BodyMedium,
        TextStyle::BodySemibold,
        TextStyle::Callout,
        TextStyle::CalloutSemibold,
        TextStyle::StateWord,
        TextStyle::Title,
        TextStyle::LargeTitle,
        TextStyle::Mono,
    ];

    pub const fn size(self) -> f32 {
        match self {
            TextStyle::Caption | TextStyle::CaptionSemibold => 11.0,
            TextStyle::Body | TextStyle::BodyMedium | TextStyle::BodySemibold => 13.0,
            TextStyle::Callout | TextStyle::CalloutSemibold => 15.0,
            TextStyle::StateWord => 19.0,
            TextStyle::Title => 20.0,
            TextStyle::LargeTitle => 28.0,
            TextStyle::Mono => 12.0,
        }
    }

    /// CSS-style weight: 400 regular, 500 medium, 600 semibold.
    pub const fn weight(self) -> u16 {
        match self {
            TextStyle::Caption
            | TextStyle::Body
            | TextStyle::Callout
            | TextStyle::LargeTitle
            | TextStyle::Mono => 400,
            TextStyle::BodyMedium | TextStyle::StateWord => 500,
            TextStyle::CaptionSemibold
            | TextStyle::BodySemibold
            | TextStyle::CalloutSemibold
            | TextStyle::Title => 600,
        }
    }

    /// One line's height in points: the system font sets about 1.2 times the size, rounded up to a whole point.
    pub const fn line_height(self) -> f32 {
        match self {
            TextStyle::Caption | TextStyle::CaptionSemibold => 14.0,
            TextStyle::Body | TextStyle::BodyMedium | TextStyle::BodySemibold => 16.0,
            TextStyle::Callout | TextStyle::CalloutSemibold => 19.0,
            TextStyle::StateWord => 24.0,
            TextStyle::Title => 25.0,
            TextStyle::LargeTitle => 34.0,
            TextStyle::Mono => 16.0,
        }
    }

    pub const fn tracking(self) -> f32 {
        0.0
    }

    pub const fn family(self) -> FontFamily {
        match self {
            TextStyle::Mono => FontFamily::Mono,
            _ => FontFamily::Text,
        }
    }

    /// The Swift way to ask for it: `Font.castle(.body, .medium)`.
    pub const fn swift_name(self) -> &'static str {
        match self {
            TextStyle::Caption => "caption",
            TextStyle::CaptionSemibold => "caption, semibold",
            TextStyle::Body => "body",
            TextStyle::BodyMedium => "body, medium",
            TextStyle::BodySemibold => "body, semibold",
            TextStyle::Callout => "callout",
            TextStyle::CalloutSemibold => "callout, semibold",
            TextStyle::StateWord => "stateWord, medium",
            TextStyle::Title => "title, semibold",
            TextStyle::LargeTitle => "largeTitle",
            TextStyle::Mono => "(monospaced)",
        }
    }
}
