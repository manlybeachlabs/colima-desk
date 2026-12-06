import SwiftUI

/// The list and detail layout of the resource pages (Images, Volumes, Networks), the same one the Containers page draws: a 352 list column (a search
/// row, the rows), a hairline, and a detail pane that says "No Selection" until a row is chosen. The title, the subtitle, the list's buttons, the
/// New button, the item's tabs and actions are in the window's one toolbar row (`pageToolbar`), not in the page.
/// Ids: `<resource>-detail-empty` for the empty pane.
public struct ListDetailPage<Controls: View, Toolbar: View, ListContent: View, Detail: View, New: View, Actions: View>: View {
    @Environment(\.palette) private var p
    @Environment(\.detailWindow) private var detailWindow
    public static var listWidth: CGFloat { 352 }

    let title: String
    let subtitle: String?
    let resource: String
    let hasDetail: Bool
    let tabs: ToolbarTabs?
    let controls: Controls
    let toolbar: Toolbar
    let list: ListContent
    let detail: Detail
    let new: New
    let actions: Actions
    let onClearSelection: (() -> Void)?
    @State private var listHeight: CGFloat = 0

    /// `controls`: the list column's icon buttons (sort, search, refresh) in the toolbar; `new`: the New button at the detail column's start;
    /// `tabs` and `actions`: the selected item's, over the detail column; `toolbar`: the row above the list (search field).
    public init(_ title: String, subtitle: String?, resource: String, hasDetail: Bool, tabs: ToolbarTabs? = nil, @ViewBuilder controls: () -> Controls,
                @ViewBuilder new: () -> New = { EmptyView() }, @ViewBuilder actions: () -> Actions = { EmptyView() },
                onClearSelection: (() -> Void)? = nil, @ViewBuilder toolbar: () -> Toolbar, @ViewBuilder list: () -> ListContent, @ViewBuilder detail: () -> Detail) {
        self.title = title; self.subtitle = subtitle; self.resource = resource; self.hasDetail = hasDetail; self.tabs = tabs
        self.controls = controls(); self.toolbar = toolbar(); self.list = list(); self.detail = detail(); self.new = new(); self.actions = actions()
        self.onClearSelection = onClearSelection
    }

    public var body: some View {
        Group { if detailWindow { detailPane } else { page } }
            .pageToolbar(title, subtitle: subtitle, resource: resource, tabs: hasDetail ? tabs : nil, newItemWindow: hasDetail,
                         listButtons: { controls }, new: { new }, actions: { if hasDetail { actions } })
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
                toolbar.padding(.horizontal, CastleSpace.pageMargin).padding(.top, CastleSpace.s).padding(.bottom, CastleSpace.s)
                list.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                    .onGeometryChange(for: CGFloat.self, of: { $0.size.height }) { listHeight = $0 }
                    .environment(\.listViewportHeight, listHeight)
                    .environment(\.clearSelection, hasDetail ? onClearSelection : nil)
                    .overlay(alignment: .bottomTrailing) {
                        // Clicking the list's empty space clears the selection (as Esc does); this element is that click for Accessibility.
                        if hasDetail, let onClearSelection {
                            Color.clear.frame(width: 1, height: 1).accessibilityElement().accessibilityLabel("Clear selection")
                                .accessibilityAddTraits(.isButton).accessibilityAction { onClearSelection() }
                                .accessibilityIdentifier("\(resource)-clear-selection")
                        }
                    }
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

extension EnvironmentValues {
    /// The height of the list column's scrolling area (`ListDetailPage`), for `clearsSelectionBelowRows`.
    @Entry public var listViewportHeight: CGFloat = 0
    /// What a click on the list's empty space does (clear the selection); nil when nothing is selected.
    @Entry public var clearSelection: (() -> Void)? = nil
}

extension View {
    /// The rows of a `ListDetailPage` list: at least as tall as the list, and a click on the space under them clears the selection (OrbStack).
    public func clearsSelectionBelowRows() -> some View { modifier(ClearsSelectionBelowRows()) }
}

private struct ClearsSelectionBelowRows: ViewModifier {
    @Environment(\.listViewportHeight) private var height
    @Environment(\.clearSelection) private var clear
    func body(content: Content) -> some View {
        content
            .frame(minHeight: height, alignment: .top)
            .background { Color.clear.contentShape(Rectangle()).onTapGesture { clear?() } }
    }
}
