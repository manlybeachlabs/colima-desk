import SwiftUI

// The one scale of the design: six text sizes, three radii (and the system's), six spaces. Views name a size, a radius or a space from here instead of writing a number;
// `Font.castle(_:_:)` snaps an old size to the scale.

/// Text: six sizes by name. A screen uses at most four of them; weights are 400 body, 500 labels and row names, 600 titles and primary buttons; the state word is medium.
public enum CastleScale {
    /// Section labels, pills, the line under a row, the label under a picture.
    public static let caption: CGFloat = 11
    /// Rows, buttons, the sidebar, sheet text, notes.
    public static let body: CGFloat = 13
    /// A sheet's lead line, the alert title, a card value.
    public static let callout: CGFloat = 15
    /// The state word of a page head (Running, Stopped, Starting…), medium weight, in the normal text colour. It does not scale with the window.
    public static let stateWord: CGFloat = 19
    /// A sheet title, an error title.
    public static let title: CGFloat = 20
    /// A page title, a welcome screen.
    public static let largeTitle: CGFloat = 28

    /// The six sizes, smallest first.
    public static let sizes: [CGFloat] = [caption, body, callout, stateWord, title, largeTitle]

    /// The size an old value draws at. Under 10 pt is a mark (the letter inside a tiny avatar), not text, and stays as it is; the others go to the nearest step of the table
    /// (11.5 to 11; 12, 12.5 and 13.5 to 13; 14, 14.5, 16 and 17 to 15; 18 and 19 to 19; 22 to 20; 24, 26, 34 and anything above to 28: the 44 is gone).
    public static func snap(_ size: CGFloat) -> CGFloat {
        switch size {
        case ..<10: size
        case ..<12: caption
        case ..<14: body
        case ..<18: callout
        case ..<20: stateWord
        case ..<24: title
        default: largeTitle
        }
    }
}

/// Corners: three radii of the app's own plus the system corner. The capsule (a radius of half the height), an OS icon tile (a quarter of its size) and a mark under 7 pt are shapes, not radii of the scale.
public enum CastleRadius {
    /// A picture's corner, the selection of a list row.
    public static let control: CGFloat = 8
    /// Groups (grouped lists), notices, OS tiles, the reading area.
    public static let card: CGFloat = 14
    /// The sidebar panel, menus and popovers.
    public static let container: CGFloat = 22
    /// The window, a sheet and an alert: the corner macOS draws; the app never sets it, it only knows it (a stand-in drawn by a fixture).
    public static let system: CGFloat = 26

    /// The radii the app may write, smallest first.
    public static let all: [CGFloat] = [control, card, container, system]

    /// The radius an old value draws at where a component of this file takes a radius as a parameter (a mark under 7 pt stays; 7 to 10 is 8, 11 to 17 is 14, 18 to 23 is 22, above is 26).
    public static func snap(_ radius: CGFloat) -> CGFloat {
        switch radius {
        case ..<7: radius
        case ..<11: control
        case ..<18: card
        case ..<24: container
        default: system
        }
    }

    /// The corner of an OS icon tile: a quarter of its side (22, 28, 34 and 44 pt tiles).
    public static func tile(_ side: CGFloat) -> CGFloat { side / 4 }
}

/// Spaces: six steps. A gap, a padding or a margin is one of them; under 4 pt is a hairline or an optical offset and over 32 pt a layout offset, neither is a space.
public enum CastleSpace {
    public static let xs: CGFloat = 4
    public static let s: CGFloat = 8
    public static let m: CGFloat = 12
    public static let l: CGFloat = 16
    public static let xl: CGFloat = 24
    public static let xxl: CGFloat = 32

    /// The six steps, smallest first.
    public static let steps: [CGFloat] = [xs, s, m, l, xl, xxl]

    /// Sizes of components (dimensions, not spaces; each is one value on every board).
    public static let controlHeight: CGFloat = 30
    public static let primaryHeight: CGFloat = 36
    public static let rowMinHeight: CGFloat = 40
    public static let roundAction: CGFloat = 40
    public static let pageMargin: CGFloat = 24
    public static let narrowPageMargin: CGFloat = 16
    public static let groupPadding: CGFloat = 16
    public static let sheetPadding: CGFloat = 24
    public static let gapBetweenGroups: CGFloat = 16
}

extension Font {
    /// The design's type: the system font; `size` is snapped to the scale of six (`CastleScale.snap`), `weight` is a CSS numeric weight as a `Font.Weight`.
    public static func castle(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font { .system(size: CastleScale.snap(size), weight: weight) }

    /// A size of the scale by name.
    public static func castle(_ size: CastleScale.Name, _ weight: Font.Weight = .regular) -> Font { .system(size: size.points, weight: weight) }
}

extension CastleScale {
    /// The six sizes as values, for code that wants a name and no number: `Font.castle(.body, .medium)`.
    public enum Name: Sendable, CaseIterable {
        case caption, body, callout, stateWord, title, largeTitle
        public var points: CGFloat {
            switch self {
            case .caption: CastleScale.caption
            case .body: CastleScale.body
            case .callout: CastleScale.callout
            case .stateWord: CastleScale.stateWord
            case .title: CastleScale.title
            case .largeTitle: CastleScale.largeTitle
            }
        }
    }
}
