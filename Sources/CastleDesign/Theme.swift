import AppKit
import SwiftUI

/// Design tokens, light and dark, and with Reduce Transparency and Increase Contrast.
/// Views read them through `@Environment(\.palette)`; `PaletteRoot` picks the set from the colour scheme and the two accessibility settings, so an offscreen render
/// (`ImageRenderer`) and the live window resolve the same colours. `Palette.resolve` is the one pure function behind it.
public struct Palette: Sendable {
    /// The brand accent (`Brand.accent`). Draws selection rings, switches, progress and focus.
    public var accent: Color
    /// A quiet wash of the accent: a selected row or tile.
    public var accentSoft: Color
    /// The fill of the selected row of a list: the accent at 13 percent in light and 22 in dark; none under Increase Contrast, where `rowSelectedOutline` draws instead.
    public var rowSelected: Color
    /// The grey contract fill of the selected row on every list page (Containers, Machines, Images, Volumes, Networks): 9 percent of the text colour.
    public var listSelected: Color
    /// The 2 point outline of the selected row under Increase Contrast, in the accent; clear otherwise.
    public var rowSelectedOutline: Color
    /// The very light fill of a row under the pointer: 5 percent of the text colour, lighter than the selected tint.
    public var rowHover: Color
    /// The red of the line under a row that has a problem: the red ink darkened (lightened in dark) until it keeps 4.5 to 1 on the selected tint as well as on the plain column.
    public var rowRedInk: Color
    /// The fill of prominent buttons: the accent darkened until the white label has 4.5:1 (7:1 under Increase Contrast).
    public var accentFill: Color
    /// The colour of a text link: the accent darkened (lightened in dark) until it has 4.5:1 on a group.
    public var link: Color
    /// The label on a prominent fill, and only there (white: as a link or on a soft wash it vanishes in light mode; use `link`).
    public var accentInk: Color
    public var green, orange, red, gray: Color
    public var greenInk, orangeInk, redInk: Color
    public var greenBg, orangeBg, redBg: Color
    public var bg, bg2, bg3, page, card, card2, win, sidebar, control: Color
    /// The chosen side of a segmented choice: white in light; in dark a step lighter than `control`, so it can be told from the side that is not chosen.
    public var segmentChosen: Color
    public var text, text2, text3: Color
    public var sep, sepStrong, fill, fill2, hover: Color
    /// The navigation layer (`glass`): translucent over the page, opaque under Reduce Transparency, opaque with a 1.5 pt border under Increase Contrast.
    public var glass: Color
    /// The rim of glass: a hairline, or the 1.5 pt border in the text colour under Increase Contrast.
    public var glassRim: Color
    public var glassRimWidth: CGFloat
    /// Reduce Transparency or Increase Contrast is on: glass is an opaque fill of the same shape and nothing blurs.
    public var glassOpaque: Bool
    public var scrim: Color
    public var cardRing: Color
    public var isDark: Bool
    /// The fill of a sheet: raised above the window in dark (OrbStack's #2A2B30 over a #1C1D22 window), the page grey in light.
    public var sheet: Color = .hex(0xf3f3f6)
    /// A card inside a sheet: white in light, a step above the sheet in dark.
    public var sheetCard: Color = .hex(0xffffff)
    /// The hairline at a sheet's edge (visible in dark, where the system shadow is weak).
    public var sheetEdge: Color = .clear
    public var reduceTransparency: Bool
    public var increaseContrast: Bool

    /// The default look (the brand accent, light, nothing reduced): the palette of a fixture and of a view with no `PaletteRoot` above it.
    public static let light = resolve(dark: false)
    public static let dark = resolve(dark: true)

    /// The set for one mode. `accent` overrides the brand accent (a test); nil gives `Brand.accent`. The fill and the link are found by moving the accent toward black (toward white for a link in dark)
    /// until white text on a prominent button and a link on a group keep their ratios.
    public static func resolve(dark: Bool, reduceTransparency: Bool = false, increaseContrast: Bool = false, accent: RGB? = nil) -> Palette {
        let ic = increaseContrast
        func pick(_ light: UInt32, _ darkValue: UInt32, ic lightIC: UInt32? = nil, icDark: UInt32? = nil) -> Color {
            .hex(dark ? (ic ? icDark ?? darkValue : darkValue) : (ic ? lightIC ?? light : light))
        }
        let accents = AccentTokens.resolve(brand: accent ?? Brand.accent(dark: dark), dark: dark, increaseContrast: ic)
        let pageColor = pick(0xf3f3f6, 0x161618)
        let cardColor = pick(0xffffff, 0x222225)
        let textColor = pick(0x1d1d1f, 0xf5f5f7)
        let opaqueGlass: Color = ic ? pick(0xf2f2f6, 0x1d1d20) : pick(0xe4e4ea, 0x303034)
        let glassOpaque = reduceTransparency || ic
        let glass: Color = glassOpaque ? opaqueGlass : (dark ? .rgba(58, 58, 64, 0.52) : .rgba(255, 255, 255, 0.56))
        let rim: Color
        let rimWidth: CGFloat
        if ic { rim = textColor; rimWidth = 1.5 }
        else if reduceTransparency { rim = dark ? .rgba(255, 255, 255, 0.2) : .rgba(0, 0, 0, 0.18); rimWidth = 0.5 }
        else { rim = dark ? .rgba(255, 255, 255, 0.2) : .rgba(255, 255, 255, 0.75); rimWidth = 0.5 }
        let text2 = pick(0x5c5c63, 0xa9a9b1, ic: 0x3d3d43, icDark: 0xd0d0d6)
        let sep: Color = ic ? (dark ? .rgba(255, 255, 255, 0.5) : .rgba(0, 0, 0, 0.45)) : (dark ? .rgba(255, 255, 255, 0.1) : .rgba(0, 0, 0, 0.09))
        let sep2: Color = ic ? (dark ? .rgba(255, 255, 255, 0.8) : .rgba(0, 0, 0, 0.7)) : (dark ? .rgba(255, 255, 255, 0.2) : .rgba(0, 0, 0, 0.16))
        var palette = Palette(
            accent: accents.accent, accentSoft: accents.soft,
            rowSelected: ic ? .clear : accents.soft, listSelected: dark ? .rgba(245, 245, 247, 0.09) : .rgba(29, 29, 31, 0.09), rowSelectedOutline: ic ? accents.accent : .clear, rowHover: dark ? .rgba(245, 245, 247, 0.05) : .rgba(29, 29, 31, 0.05), rowRedInk: pick(0xb0261b, 0xff8a82, ic: 0xa8140a, icDark: 0xff8a82),
            accentFill: accents.fill, link: accents.link, accentInk: .white,
            green: pick(0x1d9a45, 0x35d062, ic: 0x0b6b2a, icDark: 0x5fe083), orange: pick(0xc06800, 0xffa31a, ic: 0x8a4400, icDark: 0xffb340),
            red: pick(0xd4372c, 0xff6259, ic: 0xa8140a, icDark: 0xff8a82), gray: .hex(0x8e8e93),
            greenInk: pick(0x17753a, 0x35d062, ic: 0x0b6b2a, icDark: 0x5fe083), orangeInk: pick(0x8f4c00, 0xffa31a, ic: 0x6e3600, icDark: 0xffb340),
            redInk: pick(0xc42f24, 0xff7d75, ic: 0xa8140a, icDark: 0xff8a82),
            greenBg: dark ? .rgba(53, 208, 98, 0.16) : .rgba(29, 154, 69, 0.12), orangeBg: dark ? .rgba(255, 163, 26, 0.16) : .rgba(192, 104, 0, 0.12),
            redBg: dark ? .rgba(255, 98, 89, 0.16) : .rgba(212, 55, 44, 0.11),
            bg: cardColor, bg2: pick(0xf7f7fa, 0x2a2a2e), bg3: pick(0xe8e8ea, 0x3f3f42), page: pageColor, card: cardColor, card2: pick(0xf7f7fa, 0x2a2a2e), win: pick(0xececf0, 0x1b1b1e),
            sidebar: pick(0xf7f7fa, 0x2a2a2e), control: pick(0xffffff, 0x3a3a3e), segmentChosen: pick(0xffffff, 0x68686e, ic: 0xffffff, icDark: 0x6e6e74),
            text: textColor, text2: text2, text3: pick(0x8a8a91, 0x7d7d86, ic: 0x4d4d54, icDark: 0xc0c0c8),
            sep: sep, sepStrong: sep2,
            fill: .rgba(120, 120, 128, dark ? (ic ? 0.22 : 0.24) : (ic ? 0.22 : 0.12)), fill2: .rgba(120, 120, 128, dark ? 0.34 : 0.2),
            hover: .rgba(120, 120, 128, dark ? 0.18 : 0.1),
            glass: glass, glassRim: rim, glassRimWidth: rimWidth, glassOpaque: glassOpaque,
            scrim: dark ? .rgba(0, 0, 0, 0.4) : .rgba(20, 20, 30, 0.22), cardRing: sep,
            isDark: dark, reduceTransparency: reduceTransparency, increaseContrast: ic)
        palette.sheet = pick(0xf3f3f6, 0x2a2b30, icDark: 0x2e2f34)
        palette.sheetCard = pick(0xffffff, 0x35363b, icDark: 0x3a3b40)
        palette.sheetEdge = dark ? (ic ? .rgba(255, 255, 255, 0.5) : .rgba(255, 255, 255, 0.12)) : (ic ? .rgba(0, 0, 0, 0.45) : .clear)
        return palette
    }

    func color(_ tone: Tone) -> Color {
        switch tone {
        case .green: green
        case .accent: accent
        case .gray: gray
        case .orange: orange
        case .red: red
        }
    }

    func ink(_ tone: Tone) -> Color {
        switch tone {
        case .green: greenInk
        case .accent: link
        case .gray: text2
        case .orange: orangeInk
        case .red: redInk
        }
    }
}

/// The state color of a dot, a badge or a status line.
public enum Tone: String, Sendable, CaseIterable { case green, accent, gray, orange, red }

/// The one place the accent colour lives. Change these two values (and nothing else) to re-colour the app: the prominent fill, the link and the soft wash are derived from them.
/// A teal-green close to Colima's own feel.
public enum Brand {
    public static let accentLight = RGB(hex: 0x1FA88A)
    public static let accentDark = RGB(hex: 0x3CC4A4)
    public static func accent(dark: Bool) -> RGB { dark ? accentDark : accentLight }
}

/// A colour as sRGB components 0 to 1, the form the contrast arithmetic and the accent derivation work in (a `Color` cannot be read back reliably, an `NSColor` can).
public struct RGB: Equatable, Sendable {
    public var r, g, b: Double
    public init(_ r: Double, _ g: Double, _ b: Double) { self.r = r; self.g = g; self.b = b }
    public init(hex: UInt32) { self.init(Double((hex >> 16) & 0xff) / 255, Double((hex >> 8) & 0xff) / 255, Double(hex & 0xff) / 255) }
    public init?(_ color: NSColor) {
        guard let c = color.usingColorSpace(.sRGB) else { return nil }
        self.init(Double(c.redComponent), Double(c.greenComponent), Double(c.blueComponent))
    }
    public var color: Color { Color(.sRGB, red: r, green: g, blue: b) }
    /// WCAG relative luminance.
    public var luminance: Double {
        func lin(_ v: Double) -> Double { v <= 0.03928 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4) }
        return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    }
    /// WCAG contrast ratio against `other`.
    public func contrast(with other: RGB) -> Double {
        let a = luminance, b = other.luminance
        return (max(a, b) + 0.05) / (min(a, b) + 0.05)
    }
    /// This colour moved toward `target` by `amount` (0 to 1).
    func mixed(with target: RGB, _ amount: Double) -> RGB { RGB(r + (target.r - r) * amount, g + (target.g - g) * amount, b + (target.b - b) * amount) }
    /// Within one 8-bit step of `other` on every channel.
    func isClose(to other: RGB) -> Bool { abs(r - other.r) < 1.5 / 255 && abs(g - other.g) < 1.5 / 255 && abs(b - other.b) < 1.5 / 255 }
}

/// The accent and the three tokens made from it: the accent as it is, a quiet wash of it, `fill` (white text on it has 4.5:1) and `link` (4.5:1 on a group).
/// They are found by moving the accent toward black (toward white for a link in dark) until the ratio holds.
public enum AccentTokens {
    public struct Set { public var accent, soft, fill, link: Color }
    /// The surfaces the ratios are measured on.
    static let cardLight = RGB(hex: 0xffffff), cardDark = RGB(hex: 0x222225)

    public static func resolve(brand: RGB, dark: Bool, increaseContrast ic: Bool) -> Set {
        let card = dark ? cardDark : cardLight
        let needFill = ic ? 7.0 : 4.5, needLink = ic ? 7.0 : 4.5
        let fill = darkened(brand, until: { $0.contrast(with: RGB(1, 1, 1)) >= needFill })
        // A link: darker than the accent on a light card, lighter on a dark one.
        let link = dark ? lightened(brand, until: { $0.contrast(with: card) >= needLink }) : darkened(brand, until: { $0.contrast(with: card) >= needLink })
        let accent = ic ? (dark ? lightened(brand, until: { $0.contrast(with: card) >= 7 }) : darkened(brand, until: { $0.contrast(with: card) >= 7 })) : brand
        return Set(accent: accent.color, soft: Color(.sRGB, red: brand.r, green: brand.g, blue: brand.b, opacity: dark ? 0.22 : 0.13), fill: fill.color, link: link.color)
    }
    static func darkened(_ start: RGB, until holds: (RGB) -> Bool) -> RGB {
        var amount = 0.0
        var value = start
        while !holds(value) && amount < 1 { amount += 0.02; value = start.mixed(with: RGB(0, 0, 0), amount) }
        return value
    }

    static func lightened(_ start: RGB, until holds: (RGB) -> Bool) -> RGB {
        var amount = 0.0
        var value = start
        while !holds(value) && amount < 1 { amount += 0.02; value = start.mixed(with: RGB(1, 1, 1), amount) }
        return value
    }
}

extension Color {
    static func hex(_ value: UInt32, _ opacity: Double = 1) -> Color {
        Color(.sRGB, red: Double((value >> 16) & 0xff) / 255, green: Double((value >> 8) & 0xff) / 255, blue: Double(value & 0xff) / 255, opacity: opacity)
    }
    static func rgba(_ r: Double, _ g: Double, _ b: Double, _ a: Double) -> Color {
        Color(.sRGB, red: r / 255, green: g / 255, blue: b / 255, opacity: a)
    }
}

private struct PaletteKey: EnvironmentKey { static let defaultValue = Palette.light }
extension EnvironmentValues {
    public var palette: Palette {
        get { self[PaletteKey.self] }
        set { self[PaletteKey.self] = newValue }
    }
}

/// The two accessibility settings the palette follows. The system's own values are read by `PaletteRoot` (`accessibilityReduceTransparency`, `colorSchemeContrast`); this adds a way to force either one
/// on, for offscreen pictures: the person's setting never turns off by this.
public struct AccessibilityForce: Equatable, Sendable {
    public var reduceTransparency = false
    public var increaseContrast = false
    public init(reduceTransparency: Bool = false, increaseContrast: Bool = false) { self.reduceTransparency = reduceTransparency; self.increaseContrast = increaseContrast }
}

private struct AccessibilityForceKey: EnvironmentKey { static let defaultValue = AccessibilityForce() }
extension EnvironmentValues {
    public var accessibilityForce: AccessibilityForce {
        get { self[AccessibilityForceKey.self] }
        set { self[AccessibilityForceKey.self] = newValue }
    }
}

private struct StaticRenderKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    /// True while a view is rendered offscreen by `ImageRenderer` (snapshots, the gallery): AppKit-backed controls (scroll views,
    /// text fields) do not render there, so views draw their plain equivalents.
    public var isStaticRender: Bool {
        get { self[StaticRenderKey.self] }
        set { self[StaticRenderKey.self] = newValue }
    }
}

private struct PopoverHostedKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    /// True inside a system popover, which draws its own background, arrow and shadow.
    public var popoverHosted: Bool {
        get { self[PopoverHostedKey.self] }
        set { self[PopoverHostedKey.self] = newValue }
    }
}

/// A scroll view that is a plain stack when rendered offscreen.
public struct CastleScroll<Content: View>: View {
    @Environment(\.isStaticRender) private var isStatic
    let content: Content
    public init(@ViewBuilder _ content: () -> Content) { self.content = content() }
    public var body: some View {
        if isStatic { content.fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, minHeight: 0, maxHeight: .infinity, alignment: .top).clipped() }
        else { ScrollView { content }.scrollIndicators(.hidden) }
    }
}

/// Put once at the root of a window, sheet or render: resolves the palette from the colour scheme, Reduce Transparency and Increase Contrast.
public struct PaletteRoot<Content: View>: View {
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceTransparency) private var systemReduceTransparency
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityForce) private var force
    private let content: Content
    public init(@ViewBuilder _ content: () -> Content) { self.content = content() }
    public var body: some View {
        let palette = Palette.resolve(dark: scheme == .dark, reduceTransparency: systemReduceTransparency || force.reduceTransparency,
                                      increaseContrast: contrast == .increased || force.increaseContrast)
        content
            .environment(\.palette, palette)
            .foregroundStyle(palette.text)
            .font(.castle(CastleScale.body))
    }
}
