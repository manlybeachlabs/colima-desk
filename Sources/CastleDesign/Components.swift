import SwiftUI

// MARK: Marks

/// A small dot for a state: green running, accent working, gray stopped, orange needs a look.
public struct StatusDot: View {
    @Environment(\.palette) private var p
    let tone: Tone
    let size: CGFloat
    public init(_ tone: Tone, size: CGFloat = 8) { self.tone = tone; self.size = size }
    public var body: some View { Circle().fill(p.color(tone)).frame(width: size, height: size) }
}

public struct Badge: View {
    @Environment(\.palette) private var p
    let text: String
    let tone: Tone
    public init(_ text: String, tone: Tone = .gray) { self.text = text; self.tone = tone }
    public var body: some View {
        let ink: Color = tone == .gray ? p.text2 : p.ink(tone)
        let background: Color = switch tone {
        case .gray: p.fill
        case .accent: p.accentSoft
        case .green: p.greenBg
        case .orange: p.orangeBg
        case .red: p.redBg
        }
        Text(text)
            .font(.castle(.caption, .semibold))
            .foregroundStyle(ink)
            .padding(.horizontal, CastleSpace.s)
            .frame(minHeight: 20)
            .background(Capsule().fill(background))
            .fixedSize()
    }
}

/// A thin progress bar: a track and a fill.
public struct Meter: View {
    @Environment(\.palette) private var p
    let value: Double
    let height: CGFloat
    let fill: AnyShapeStyle?
    public init(_ value: Double, height: CGFloat = 6, fill: AnyShapeStyle? = nil) { self.value = value; self.height = height; self.fill = fill }
    public var body: some View {
        GeometryReader { proxy in
            ZStack(alignment: .leading) {
                Capsule().fill(p.fill)
                Capsule().fill(fill ?? AnyShapeStyle(p.accent)).frame(width: max(height, proxy.size.width * CGFloat(min(1, max(0, value)))))
            }
        }
        .frame(height: height)
    }
}

/// A progress bar with no known amount: a short fill that slides along the track.
public struct IndeterminateMeter: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    let height: CGFloat
    @State private var phase: CGFloat = 0
    public init(height: CGFloat = 6) { self.height = height }
    public var body: some View {
        GeometryReader { proxy in
            ZStack(alignment: .leading) {
                Capsule().fill(p.fill)
                Capsule().fill(p.accent).frame(width: proxy.size.width * 0.3).offset(x: proxy.size.width * 0.7 * phase)
            }
            .clipShape(Capsule())
        }
        .frame(height: height)
        .onAppear { guard !isStatic else { return }; withAnimation(.easeInOut(duration: 1.1).repeatForever(autoreverses: true)) { phase = 1 } }
    }
}

// MARK: Buttons

public enum CastleButtonKind: Sendable { case primary, secondary, plain, destructive, destructiveSolid }
public enum CastleButtonSize: Sendable { case regular, small, big, bigIcon, icon, cta
    /// A 30 pt circle: the sidebar's gear.
    case controlIcon
    /// A page's top row.
    case compact, compactIcon }

public struct CastleButtonStyle: ButtonStyle {
    @Environment(\.palette) private var p
    @Environment(\.isEnabled) private var enabled
    /// Inside a sheet's footer a regular button is 24 pt high (`SheetSurface`, docs/contracts/sheets.md).
    @Environment(\.inSheetFooter) private var inSheetFooter
    let kind: CastleButtonKind
    let size: CastleButtonSize
    /// Draws the pressed look without a press (the gallery).
    let forcePressed: Bool
    public init(_ kind: CastleButtonKind = .secondary, size: CastleButtonSize = .regular, forcePressed: Bool = false) { self.kind = kind; self.size = size; self.forcePressed = forcePressed }

    public func makeBody(configuration: Configuration) -> some View {
        let metrics = inSheetFooter && (size == .regular || size == .small) ? Self.sheetFooterMetrics : Self.metrics(size)
        let (background, foreground) = colors()
        let shape = Self.shape(size)
        configuration.label
            .font(.castle(metrics.font, metrics.weight))
            .foregroundStyle(foreground)
            .padding(.horizontal, metrics.horizontal)
            .frame(minWidth: metrics.minWidth, minHeight: metrics.height)
            .background { Self.fill(shape: shape, size: size, kind: kind, background: background) }
            .opacity(enabled || kind == .primary ? 1 : 0.45)
            .scaleEffect(configuration.isPressed || forcePressed ? 0.97 : 1)
            .brightness(configuration.isPressed || forcePressed ? -0.05 : 0)
            .contentShape(shape)
    }

    /// A round action (a page's Terminal, Stop, Settings, More) is a glass circle; every other button is a flat capsule fill.
    @ViewBuilder private static func fill(shape: AnyShape, size: CastleButtonSize, kind: CastleButtonKind, background: Color) -> some View {
        if size.isRoundAction && kind == .secondary { RoundActionGlass() } else { shape.fill(background) }
    }

    private func colors() -> (Color, Color) {
        switch kind {
        case .primary: enabled ? (p.accentFill, p.accentInk) : (p.fill2, p.text3)
        case .secondary: (p.fill, p.text)
        case .plain: (.clear, p.link)
        case .destructive: (p.redBg, p.redInk)
        case .destructiveSolid: (p.red, .white)
        }
    }

    struct Metrics { let height: CGFloat; let horizontal: CGFloat; let font: CastleScale.Name; let weight: Font.Weight; var minWidth: CGFloat = 0 }
    /// The two heights: a control is 30 pt and a prominent one 36; a round action is 40 pt. The old sizes map onto them (one version: no size draws a height the scale does not have).
    static func metrics(_ size: CastleButtonSize) -> Metrics {
        switch size {
        case .regular, .small: Metrics(height: CastleSpace.controlHeight, horizontal: CastleSpace.l, font: .body, weight: .medium)
        case .big, .cta, .compact: Metrics(height: CastleSpace.primaryHeight, horizontal: CastleSpace.xl, font: .body, weight: .semibold)
        case .icon: Metrics(height: CastleSpace.primaryHeight, horizontal: CastleSpace.l, font: .body, weight: .semibold, minWidth: 40)
        case .bigIcon, .compactIcon: Metrics(height: CastleSpace.roundAction, horizontal: 0, font: .body, weight: .medium, minWidth: CastleSpace.roundAction)
        case .controlIcon: Metrics(height: CastleSpace.controlHeight, horizontal: 0, font: .body, weight: .medium, minWidth: CastleSpace.controlHeight)
        }
    }
    private static func shape(_ size: CastleButtonSize) -> AnyShape {
        size.isCircle ? AnyShape(Circle()) : AnyShape(Capsule())
    }
}

extension CastleButtonSize {
    /// The sizes that are a 40 pt circle (a round action), not a capsule.
    var isRoundAction: Bool { self == .bigIcon || self == .compactIcon }
    var isCircle: Bool { isRoundAction || self == .controlIcon }
}

/// The glass of a round action: the system's glass in the live window, a plain fill of the palette's glass (opaque with a rim under Reduce Transparency and Increase Contrast) where nothing can draw glass.
struct RoundActionGlass: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    var body: some View {
        if isStatic || p.glassOpaque {
            Circle().fill(p.glass).overlay { Circle().strokeBorder(p.glassRim, lineWidth: p.glassRimWidth) }
        } else {
            Color.clear.glassEffect(.regular.interactive(), in: Circle())
        }
    }
}

public extension ButtonStyle where Self == CastleButtonStyle {
    static func castle(_ kind: CastleButtonKind = .secondary, size: CastleButtonSize = .regular, forcePressed: Bool = false) -> CastleButtonStyle { CastleButtonStyle(kind, size: size, forcePressed: forcePressed) }
}

/// A label with an SF Symbol in front: `Label` without the system's spacing rules.
public struct IconLabel: View {
    let symbol: String
    let title: String
    let size: CGFloat
    public init(_ title: String, symbol: String, size: CGFloat = CastleScale.body) { self.title = title; self.symbol = symbol; self.size = size }
    public var body: some View {
        HStack(spacing: CastleSpace.xs) { Image(systemName: symbol).font(.system(size: size, weight: .medium)); Text(title) }
    }
}

// MARK: Surfaces (the group look: flat cards on the page, radius 14, hairlines, no glass: glass is the navigation layer only)

/// A group's card: the card fill with a hairline (a 1.5 pt border in the text colour under Increase Contrast), radius 14. A radius the old code asks for snaps to the scale (`CastleRadius.snap`).
public struct CardBackground: View {
    @Environment(\.palette) private var p
    let radius: CGFloat
    let selected: Bool
    public init(radius: CGFloat = CastleRadius.card, selected: Bool = false) { self.radius = CastleRadius.snap(radius); self.selected = selected }
    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        shape.fill(selected ? p.card.mix(with: p.accent, 0.07) : p.card)
            .overlay { shape.strokeBorder(selected ? p.accent : p.cardRing, lineWidth: selected ? 2 : (p.increaseContrast ? 1 : 0.5)) }
    }
}

extension Color {
    /// A simple sRGB mix, used for tints like `color-mix(in srgb, …)`.
    func mix(with other: Color, _ amount: Double) -> Color {
        let a = NSColor(self).usingColorSpace(.sRGB) ?? .black
        let b = NSColor(other).usingColorSpace(.sRGB) ?? .black
        return Color(.sRGB, red: a.redComponent * (1 - amount) + b.redComponent * amount,
                     green: a.greenComponent * (1 - amount) + b.greenComponent * amount,
                     blue: a.blueComponent * (1 - amount) + b.blueComponent * amount,
                     opacity: a.alphaComponent * (1 - amount) + b.alphaComponent * amount)
    }
}

/// A group (a grouped list): a label of 11 pt above it and the rows in one card of radius 14 with a hairline between rows.
public struct FormGroup<Content: View>: View {
    @Environment(\.palette) private var p
    let title: String?
    let content: Content
    public init(_ title: String? = nil, @ViewBuilder content: () -> Content) { self.title = title; self.content = content() }
    public var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            if let title { Text(title).font(.castle(.caption, .semibold)).foregroundStyle(p.text2).padding(.leading, CastleSpace.xs) }
            VStack(spacing: 0) { content }
                .background { CardBackground() }
                .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
        }
    }
}

public struct FormRow<Trailing: View>: View {
    @Environment(\.palette) private var p
    let label: String
    let detail: String?
    let showsDivider: Bool
    let labelWidth: CGFloat
    let trailing: Trailing
    public init(_ label: String, detail: String? = nil, divider: Bool = true, labelWidth: CGFloat = 190, @ViewBuilder trailing: () -> Trailing) {
        self.label = label; self.detail = detail; self.showsDivider = divider; self.labelWidth = labelWidth; self.trailing = trailing()
    }
    public var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .center, spacing: CastleSpace.m) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(label).font(.castle(.body))
                    if let detail { Text(detail).font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true) }
                }
                .frame(width: labelWidth, alignment: .leading)
                Spacer(minLength: 0)
                trailing
            }
            .padding(.horizontal, CastleSpace.groupPadding)
            .padding(.vertical, CastleSpace.s)
            .frame(minHeight: CastleSpace.rowMinHeight)
            if showsDivider { Rectangle().fill(p.sep).frame(height: p.increaseContrast ? 1 : 0.5).padding(.leading, CastleSpace.groupPadding) }
        }
    }
}

/// A segmented control (Cable | Wi-Fi): a capsule, the chosen segment raised on the control colour.
public struct SegmentedChoice: View {
    @Environment(\.palette) private var p
    let options: [String]
    let selection: Int
    let onSelect: (Int) -> Void
    /// One accessibility id per segment (nil: none), so a flow can press a side by id.
    let ids: [String]?
    public init(_ options: [String], selection: Int, ids: [String]? = nil, onSelect: @escaping (Int) -> Void = { _ in }) {
        self.options = options; self.selection = selection; self.ids = ids; self.onSelect = onSelect
    }

    /// The id of a segment, if ids were given.
    public func segmentID(_ index: Int) -> String? { ids.flatMap { index < $0.count ? $0[index] : nil } }
    public var body: some View {
        HStack(spacing: 1) {
            ForEach(options.indices, id: \.self) { index in
                Button { onSelect(index) } label: {
                    Text(options[index]).font(.castle(.body, .medium)).padding(.horizontal, CastleSpace.m).frame(minHeight: 26)
                        .background {
                            if index == selection { Capsule().fill(p.segmentChosen).shadow(color: .black.opacity(0.18), radius: 1.5, y: 0.5) }
                        }
                }
                .buttonStyle(.plain).focusEffectDisabled()   // no keyboard ring on a side that is not chosen
                .accessibilityLabel(options[index]).accessibilityAddTraits(index == selection ? .isSelected : [])   // each segment is named by its own title, never by the group's label
                .modifier(OptionalIdentifier(id: segmentID(index)))
            }
        }
        .padding(2)
        .background(Capsule().fill(p.fill))
        .accessibilityElement(children: .contain)   // a label given to the choice names the group, not every segment
    }
}

/// Sets an accessibility id only when there is one.
struct OptionalIdentifier: ViewModifier {
    let id: String?
    func body(content: Content) -> some View {
        if let id { content.accessibilityIdentifier(id) } else { content }
    }
}

/// A filled input in the design's look: a capsule of 30 pt.
public struct CastleField: View {
    @Environment(\.palette) private var p
    @Binding var text: String
    let placeholder: String
    /// What a screen reader says for the field: the title of its row ("Name", "Code"), never its value. Required, so no sheet has a field without one.
    let label: String
    let width: CGFloat?
    let font: Font
    public init(_ placeholder: String = "", label: String, text: Binding<String>, width: CGFloat? = nil, font: Font = .castle(CastleScale.body)) {
        self.placeholder = placeholder; self.label = label; self._text = text; self.width = width; self.font = font
    }
    @Environment(\.isStaticRender) private var isStatic
    public var body: some View {
        Group {
            if isStatic { Text(text.isEmpty ? placeholder : text).foregroundStyle(text.isEmpty ? p.text3 : p.text).frame(maxWidth: .infinity, alignment: .leading) }
            else { TextField(label, text: $text, prompt: Text(placeholder)).textFieldStyle(.plain) }
        }
            .accessibilityLabel(label)
            .font(font)
            .padding(.horizontal, CastleSpace.m)
            .frame(width: width, height: CastleSpace.controlHeight)
            .background(Capsule().fill(p.fill))
    }
}

extension View {
    /// Escape and ⌘. close a sheet that has only a Done: a button nobody sees takes the cancel key, so the close does not depend on what SwiftUI does for a sheet.
    func closesOnEscape(_ close: @escaping () -> Void) -> some View {
        background { Button("", action: close).keyboardShortcut(.cancelAction).opacity(0).frame(width: 0, height: 0).accessibilityHidden(true) }
    }
}

/// A notice: a group-shaped box (radius 14) with an orange or blue wash and one action (one at most on a screen).
public struct NoticeBox<Content: View>: View {
    @Environment(\.palette) private var p
    let tint: Tone
    let content: Content
    public init(tint: Tone = .accent, @ViewBuilder content: () -> Content) { self.tint = tint; self.content = content() }
    public var body: some View {
        let wash: Color = switch tint {
        case .accent: p.accentSoft
        case .red: p.redBg
        case .green: p.greenBg
        case .gray: p.fill
        case .orange: p.orangeBg
        }
        let edge: Color = switch tint {
        case .accent: p.accent
        case .red: p.red
        case .green: p.green
        case .gray: p.gray
        case .orange: p.orange
        }
        HStack(alignment: .top, spacing: CastleSpace.m) { content }
            .padding(CastleSpace.l)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).fill(wash))
            .overlay(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous).strokeBorder(edge.opacity(p.increaseContrast ? 1 : 0.3), lineWidth: p.increaseContrast ? 1.5 : 0.5))
    }
}
// MARK: Status shapes

/// The shape that stands before a state word. One shape per kind of state; colour tints it and never carries the state alone.
public enum StatusShape: String, Sendable, CaseIterable {
    /// Running.
    case dot
    /// Paused.
    case bars
    /// Stopped.
    case ring
    /// Something is going on (Starting…, Stopping…). It turns.
    case arc
    /// What waits for the person (orange).
    case diamond
    /// What went wrong (red).
    case triangle

    public var tone: Tone {
        switch self {
        case .dot: .green
        case .arc: .accent
        case .bars, .ring: .gray
        case .diamond: .orange
        case .triangle: .red
        }
    }
}

private struct TriangleShape: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Path()
        path.move(to: CGPoint(x: rect.minX + rect.width * 0.5, y: rect.minY + rect.height * 0.12))
        path.addLine(to: CGPoint(x: rect.minX + rect.width * 0.92, y: rect.minY + rect.height * 0.86))
        path.addLine(to: CGPoint(x: rect.minX + rect.width * 0.08, y: rect.minY + rect.height * 0.86))
        path.closeSubpath()
        return path
    }
}

/// A status shape of `size` points drawn in a 10 by 10 box. The turning arc turns, except under Reduce Motion and in a static picture.
public struct StatusShapeView: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var turning = false
    let shape: StatusShape
    let size: CGFloat
    public init(_ shape: StatusShape, size: CGFloat = StatusMetrics.rowShape) { self.shape = shape; self.size = size }

    public var body: some View {
        let ink = p.ink(shape.tone)
        let unit = size / 10
        Group {
            switch shape {
            case .dot:
                Circle().fill(ink).frame(width: 8 * unit, height: 8 * unit)
            case .arc:
                Circle().trim(from: 0, to: 0.64).stroke(ink, style: StrokeStyle(lineWidth: 1.6 * unit, lineCap: .round)).frame(width: 7 * unit, height: 7 * unit)
                    .rotationEffect(.degrees(turning ? 360 : 0))
                    .onAppear { if !isStatic, !reduceMotion { withAnimation(.linear(duration: 1.1).repeatForever(autoreverses: false)) { turning = true } } }
            case .ring:
                Circle().strokeBorder(ink, lineWidth: 1.5 * unit).frame(width: 6.8 * unit, height: 6.8 * unit)
            case .bars:
                HStack(spacing: 1.8 * unit) {
                    RoundedRectangle(cornerRadius: 0.8 * unit, style: .continuous).fill(ink).frame(width: 2.2 * unit, height: 7 * unit)
                    RoundedRectangle(cornerRadius: 0.8 * unit, style: .continuous).fill(ink).frame(width: 2.2 * unit, height: 7 * unit)
                }
            case .diamond:
                RoundedRectangle(cornerRadius: 1.2 * unit, style: .continuous).fill(ink).frame(width: 6 * unit, height: 6 * unit).rotationEffect(.degrees(45))
            case .triangle:
                TriangleShape().fill(ink).overlay { TriangleShape().stroke(ink, style: StrokeStyle(lineWidth: unit, lineJoin: .round)) }.frame(width: size, height: size)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// The sizes of the status component (points).
public enum StatusMetrics {
    /// The shape in a page head (the word is 19 points, `CastleScale.stateWord`).
    public static let headShape: CGFloat = 16
    /// The shape in a row of a list or a card (the word is 13 points, `CastleScale.body`).
    public static let rowShape: CGFloat = 14
    /// The space between the shape and the word.
    public static let gap: CGFloat = CastleSpace.s
    /// The room a shape alone takes at the right end of a row, so the marks of all rows stand on one centre line.
    public static let column: CGFloat = 18
}

/// How big a status is drawn.
public enum StatusSize: Sendable {
    /// A page head: a 16-point shape, then the word in 19 points, medium, in the normal text colour.
    case head
    /// A row or a card: a 14-point shape, then the word in 13 points, medium, in the secondary colour.
    case row

    var shape: CGFloat { self == .head ? StatusMetrics.headShape : StatusMetrics.rowShape }
    var font: Font { self == .head ? .castle(.stateWord, .medium) : .castle(.body, .medium) }
}

/// The one status component: the shape, then the word, on one line. It is one accessibility element named by the word, never by the shape alone.
/// `showsWord: false` draws the shape only (the right end of a row, where the row's own text says the word); it is then still named by the word.
public struct StatusView: View {
    @Environment(\.palette) private var p
    let shape: StatusShape
    let word: String
    let size: StatusSize
    let showsWord: Bool
    public init(_ shape: StatusShape, word: String, size: StatusSize = .head, showsWord: Bool = true) { self.shape = shape; self.word = word; self.size = size; self.showsWord = showsWord }

    public var body: some View {
        HStack(spacing: StatusMetrics.gap) {
            StatusShapeView(shape, size: size.shape)
            if showsWord {
                Text(word).font(size.font).foregroundStyle(size == .head ? p.text : p.text2).lineLimit(1).fixedSize()
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(word.replacingOccurrences(of: "…", with: ""))
    }
}
