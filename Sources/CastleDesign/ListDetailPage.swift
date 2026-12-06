import SwiftUI

/// The list and detail layout of the resource pages (Images, Volumes, Networks), the same one the Containers page draws: a 352 list column (title row
/// with its count and buttons, a search row, the rows), a hairline, and a detail pane that says "No Selection" until a row is chosen.
/// Ids: `<resource>-detail-empty` for the empty pane.
public struct ListDetailPage<Controls: View, Toolbar: View, ListContent: View, Detail: View>: View {
    @Environment(\.palette) private var p
    @Environment(\.detailWindow) private var detailWindow
    public static var listWidth: CGFloat { 352 }

    let title: String
    let subtitle: String?
    let resource: String
    let hasDetail: Bool
    let controls: Controls
    let toolbar: Toolbar
    let list: ListContent
    let detail: Detail

    public init(_ title: String, subtitle: String?, resource: String, hasDetail: Bool, @ViewBuilder controls: () -> Controls, @ViewBuilder toolbar: () -> Toolbar,
                @ViewBuilder list: () -> ListContent, @ViewBuilder detail: () -> Detail) {
        self.title = title; self.subtitle = subtitle; self.resource = resource; self.hasDetail = hasDetail
        self.controls = controls(); self.toolbar = toolbar(); self.list = list(); self.detail = detail()
    }

    public var body: some View {
        if detailWindow { detailPane } else { page }
    }

    /// An item's own window (Open in New Window): the detail alone.
    private var detailPane: some View {
        Group {
            if hasDetail {
                detail
            } else {
                Text("This item is gone.").font(.castle(.body)).foregroundStyle(p.text2).padding(CastleSpace.xl)
                    .accessibilityIdentifier("\(resource)-detail-gone")
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }

    private var page: some View {
        HStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                PageTitleRow(title, subtitle: subtitle) { controls }
                toolbar.padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.s)
                list.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            }
            .frame(width: Self.listWidth)
            Rectangle().fill(p.sep).frame(width: 0.5)
            Group {
                if hasDetail {
                    detail
                } else {
                    Text("No Selection").font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center)
                        .padding(CastleSpace.xl)
                        .accessibilityIdentifier("\(resource)-detail-empty")
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
