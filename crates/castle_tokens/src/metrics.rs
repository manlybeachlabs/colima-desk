//! Radii, spacing, sizes. Port of `CastleScale.swift` (`CastleRadius`, `CastleSpace`) and the component sizes in `Components.swift`.

/// The corners (`CastleRadius`, `CastleScale.swift:55-65`) plus the capsule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radius {
    /// 0: a surface that meets the window's edge.
    Square,
    /// 8: a picture's corner, the selection of a list row (`CastleRadius.control`).
    Control,
    /// 14: groups, notices, reading area (`CastleRadius.card`).
    Card,
    /// 22: the sidebar panel, menus and popovers (`CastleRadius.container`).
    Container,
    /// 26: the window, a sheet and an alert (`CastleRadius.system`).
    System,
    /// Fully round ends.
    Capsule,
}

impl Radius {
    pub const ALL: [Radius; 5] = [
        Radius::Square,
        Radius::Control,
        Radius::Card,
        Radius::Container,
        Radius::System,
    ];

    /// The radius in points on macOS `major` (14, 15, 26 ...); `None` for the capsule. Pure: the caller says which system it draws for.
    /// Only the system corner differs before 26 (Tahoe's larger window, sheet and alert corner); every other radius is the design's.
    pub const fn points_on_macos(self, major: u32) -> Option<f32> {
        match self {
            Radius::System if major < 26 => Some(RADIUS_SYSTEM_BEFORE_26),
            other => other.points(),
        }
    }

    /// The radius in points on macOS 26 and later (and everywhere that is not a Mac); `None` for the capsule.
    pub const fn points(self) -> Option<f32> {
        match self {
            Radius::Square => Some(0.0),
            Radius::Control => Some(RADIUS_CONTROL),
            Radius::Card => Some(RADIUS_CARD),
            Radius::Container => Some(RADIUS_CONTAINER),
            Radius::System => Some(RADIUS_SYSTEM),
            Radius::Capsule => None,
        }
    }

    pub const fn swift_name(self) -> &'static str {
        match self {
            Radius::Square => "(none)",
            Radius::Control => "control",
            Radius::Card => "card",
            Radius::Container => "container",
            Radius::System => "system",
            Radius::Capsule => "(capsule)",
        }
    }
}

pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_CARD: f32 = 14.0;
pub const RADIUS_CONTAINER: f32 = 22.0;
pub const RADIUS_SYSTEM: f32 = 26.0;
/// The system corner before macOS 26: AppKit's window, sheet and alert corner of macOS 11 to 15 is 10 pt (Apple documents no number; this is
/// the radius those systems draw). Tahoe (26) enlarged it to what [`RADIUS_SYSTEM`] says.
pub const RADIUS_SYSTEM_BEFORE_26: f32 = 10.0;

/// The corner of an OS icon tile: a quarter of its side (`CastleRadius.tile`, `CastleScale.swift:79`).
pub const fn tile_radius(side: f32) -> f32 {
    side / 4.0
}

/// The six spacing steps (`CastleSpace`, `CastleScale.swift:84-91`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Xs,
    S,
    M,
    L,
    Xl,
    Xxl,
}

impl Space {
    pub const ALL: [Space; 6] = [
        Space::Xs,
        Space::S,
        Space::M,
        Space::L,
        Space::Xl,
        Space::Xxl,
    ];
    pub const fn points(self) -> f32 {
        match self {
            Space::Xs => S4,
            Space::S => S8,
            Space::M => S12,
            Space::L => S16,
            Space::Xl => S24,
            Space::Xxl => S32,
        }
    }
    pub const fn swift_name(self) -> &'static str {
        match self {
            Space::Xs => "xs",
            Space::S => "s",
            Space::M => "m",
            Space::L => "l",
            Space::Xl => "xl",
            Space::Xxl => "xxl",
        }
    }
}

pub const S4: f32 = 4.0;
pub const S8: f32 = 8.0;
pub const S12: f32 = 12.0;
pub const S16: f32 = 16.0;
pub const S24: f32 = 24.0;
pub const S32: f32 = 32.0;

/// Sizes of components (dimensions, not spaces). Swift names are `CastleSpace.<name>` unless said otherwise.
pub mod size {
    /// `controlHeight`: a regular button, a field, a sidebar gear (30).
    pub const CONTROL_REGULAR: f32 = 30.0;
    /// A button in a sheet's footer is 24 pt high (`docs/design-system.md`, sheets; `Components.swift:88`).
    pub const CONTROL_SMALL: f32 = 24.0;
    /// `primaryHeight`: a prominent (big, cta) button (36).
    pub const PRIMARY: f32 = 36.0;
    /// `rowMinHeight` (40).
    pub const ROW_MIN: f32 = 40.0;
    /// `roundAction`: a round glass action, the toolbar's round button (40).
    pub const TOOLBAR_ROUND: f32 = 40.0;
    /// A round icon button, regular: the 30 pt `controlIcon` circle.
    pub const ROUND_REGULAR: f32 = 30.0;
    /// A bare toolbar icon: a 28 pt hit area with an 18 pt glyph. Rust-side.
    pub const TOOLBAR_BARE: f32 = 28.0;
    pub const TOOLBAR_BARE_GLYPH: f32 = 18.0;
    /// The sidebar row's minimum height (`Navigation.swift:46`).
    pub const SIDEBAR_ROW: f32 = 30.0;
    /// A tab or segment's minimum height (`Components.swift:267`, `Navigation.swift:183`).
    pub const SEGMENT: f32 = 26.0;
    /// The padding of a segmented track (`Components.swift:277`).
    pub const SEGMENT_TRACK_PAD: f32 = 2.0;
    /// The gap between segments (`Components.swift:264`).
    pub const SEGMENT_GAP: f32 = 1.0;
    /// A badge's minimum height (`Components.swift:32`).
    pub const BADGE: f32 = 20.0;
    /// The sidebar count capsule's minimum side (`Navigation.swift:13`).
    pub const COUNT: f32 = 18.0;
    /// `pageMargin` (24).
    pub const PAGE_MARGIN: f32 = 24.0;
    pub const NARROW_PAGE_MARGIN: f32 = 16.0;
    pub const GROUP_PADDING: f32 = 16.0;
    pub const SHEET_PADDING: f32 = 24.0;
    pub const GAP_BETWEEN_GROUPS: f32 = 16.0;
    /// A sheet is 470 wide (`docs/design-system.md`, Sheets).
    pub const SHEET_WIDTH: f32 = 470.0;
    /// The empty-state symbol tile (`Page.swift:108`).
    pub const EMPTY_TILE: f32 = 44.0;
    /// The status dot (`Components.swift:10`).
    pub const DOT: f32 = 8.0;
    /// The status shape in a row and in a page head (`StatusMetrics`, `Components.swift:433-435`).
    pub const STATUS_ROW: f32 = 14.0;
    pub const STATUS_HEAD: f32 = 16.0;
    /// A meter's height (`Components.swift:44`).
    pub const METER: f32 = 6.0;
    /// A hairline (`Components.swift:188`, 0.5) and the Increase Contrast stroke (1.0).
    pub const HAIRLINE: f32 = 0.5;
    pub const CONTRAST_STROKE: f32 = 1.0;
    /// The Increase Contrast border of glass (`Theme.swift:75`).
    pub const CONTRAST_GLASS_RIM: f32 = 1.5;
    /// The selected row's outline under Increase Contrast (`Navigation.swift:48`).
    pub const SELECTED_OUTLINE: f32 = 2.0;
    /// Focus ring: Rust-side (macOS draws the system ring).
    pub const FOCUS_RING: f32 = 2.0;
    /// Mark (a small status mark) side: Rust-side.
    pub const MARK: f32 = 10.0;
}

/// Icon sizes. Swift sets a symbol's font size to a scale size (`Navigation.swift:39` `callout`, `:177` `caption`).
pub mod icon {
    pub const SMALL: f32 = 11.0;
    pub const REGULAR: f32 = 13.0;
    pub const LARGE: f32 = 15.0;
    /// The empty state's symbol (`Page.swift:130`, 20 pt).
    pub const ILLUSTRATION: f32 = 20.0;
    /// Rust-side: the small glyph that leads a row.
    pub const LIST_GLYPH: f32 = 13.0;
    /// Rust-side: a disclosure chevron box.
    pub const CHEVRON: f32 = 9.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_system_corner_changes_before_macos_26() {
        for r in [
            Radius::Square,
            Radius::Control,
            Radius::Card,
            Radius::Container,
            Radius::Capsule,
        ] {
            for major in [14, 15, 26, 27] {
                assert_eq!(r.points_on_macos(major), r.points(), "{r:?} on {major}");
            }
        }
        assert_eq!(Radius::System.points_on_macos(14), Some(10.0));
        assert_eq!(Radius::System.points_on_macos(15), Some(10.0));
        // 26 and later is the design's: nothing changes there.
        assert_eq!(Radius::System.points_on_macos(26), Some(26.0));
        assert_eq!(Radius::System.points_on_macos(27), Some(26.0));
        assert_eq!(Radius::System.points(), Some(RADIUS_SYSTEM));
    }
}
