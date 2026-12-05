import SwiftUI

/// The frame of a sheet: a title, a scrolling body and a foot with the buttons.
public struct SheetSurface<Content: View, Footer: View>: View {
    @Environment(\.palette) private var p
    let title: String
    let width: CGFloat
    let content: Content
    let footer: Footer
    public init(title: String, width: CGFloat = 560, @ViewBuilder content: () -> Content, @ViewBuilder footer: () -> Footer) { self.title = title; self.width = width; self.content = content(); self.footer = footer() }
    public var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.l) {
            Text(title).font(.castle(.title, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
            content
            HStack(spacing: CastleSpace.s) { footer }
        }
        .padding(CastleSpace.sheetPadding).frame(width: width).background(p.page)
    }
}
