import SwiftUI

/// The frame of a sheet, in OrbStack's shape (docs/contracts/sheets.md): 470 wide, a 15 pt semibold title, an optional grey message under it,
/// the body inset 20, and a foot pinned at the bottom with an optional ? button on the left and the buttons on the right (regular buttons draw
/// 24 pt high there). The fill is raised above the window in dark, with a hairline edge.
/// `SheetSurface(title: "New Volume", message: "…") { FormCard { … } } footer: { Spacer(); Button("Cancel") {…}; Button("Create") {…} }`.
public struct SheetSurface<Content: View, Footer: View>: View {
    @Environment(\.palette) private var p
    let title: String
    let message: String?
    let width: CGFloat
    let help: URL?
    let content: Content
    let footer: Footer

    /// The width of every sheet.
    public static var standardWidth: CGFloat { 470 }
    /// The inset of title, body and foot.
    public static var inset: CGFloat { 20 }
    /// The title size.
    public static var titleSize: CGFloat { 15 }
    /// The height of a regular button in the foot.
    public static var footerButtonHeight: CGFloat { CastleButtonStyle.sheetFooterMetrics.height }

    /// - Parameter width: 470 for every sheet; a wider value is kept only for a sheet with a results list (Pull: 560). A narrower one draws 470.
    public init(title: String, message: String? = nil, width: CGFloat = 470, help: URL? = nil, @ViewBuilder content: () -> Content, @ViewBuilder footer: () -> Footer) {
        self.title = title
        self.message = message
        self.width = max(width, Self.standardWidth)
        self.help = help
        self.content = content()
        self.footer = footer()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: CastleSpace.xs) {
                Text(title).font(.system(size: Self.titleSize, weight: .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
                    .accessibilityIdentifier("sheet-title")
                if let message {
                    Text(message).font(.castle(.body)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("sheet-message")
                }
            }
            .padding(.bottom, CastleSpace.m)
            content
            HStack(spacing: CastleSpace.s) {
                if let help { SheetHelpButton(url: help) }
                footer
            }
            .environment(\.inSheetFooter, true)
            .padding(.top, CastleSpace.l)
        }
        .padding(Self.inset)
        .frame(width: width, alignment: .leading)
        .background(p.sheet)
        .overlay { Rectangle().strokeBorder(p.sheetEdge, lineWidth: 1).allowsHitTesting(false) }
    }
}

/// The round ? at the left of a sheet's foot: opens the help page.
struct SheetHelpButton: View {
    @Environment(\.palette) private var p
    @Environment(\.openURL) private var openURL
    let url: URL
    var body: some View {
        Button { openURL(url) } label: {
            Text("?").font(.castle(.body, .semibold)).foregroundStyle(p.text).frame(width: 24, height: 24)
                .background(Circle().fill(p.control)).overlay(Circle().strokeBorder(p.sep))
        }
        .buttonStyle(.plain).help("Help").accessibilityLabel("Help").accessibilityIdentifier("sheet-help")
    }
}

private struct InSheetFooterKey: EnvironmentKey { static let defaultValue = false }

extension EnvironmentValues {
    /// Inside a sheet's foot: a regular castle button draws 24 pt high.
    public var inSheetFooter: Bool {
        get { self[InSheetFooterKey.self] }
        set { self[InSheetFooterKey.self] = newValue }
    }
}

extension CastleButtonStyle {
    /// A regular button in a sheet's foot: 24 pt high, as OrbStack's Cancel and Create.
    static let sheetFooterMetrics = Metrics(height: 24, horizontal: CastleSpace.m, font: .body, weight: .regular, minWidth: 66)
}
