import SwiftUI

// The fold of a list's inactive rows (owner's last notes, T2): the active rows first, then one header at the end ("Stopped 9", "Unused 3",
// "Finished 2") with the project rows' disclosure arrow; folded at first, one press shows the rows. The choice is kept per page in the app's
// settings (the page's feature keeps it); a search shows the matches inside the fold (the fold opens while the search has words).
// Shared by Containers, Volumes, Images, Networks and Pods.

/// The rules of the fold, the same on every page.
public enum InactiveFold {
    /// Whether the inactive rows show: the person opened the fold, or a search (or a filter that asks for exactly those rows) is on.
    public static func isShown(open: Bool, forced: Bool) -> Bool { open || forced }

    /// The header's accessibility id: `<resource>-inactive-toggle`.
    public static func toggleID(_ resource: String) -> String { "\(resource)-inactive-toggle" }
    /// The line above the header when nothing is active: `<resource>-none-active`.
    public static func noneActiveID(_ resource: String) -> String { "\(resource)-none-active" }
}

/// The header of the inactive rows: the disclosure arrow (as a project row's), the words and the count, one button for the whole row.
/// While the fold is forced open (a search), the arrow shows open and the press does nothing.
public struct InactiveFoldHeader: View {
    @Environment(\.palette) private var p
    let title: String
    let count: Int
    let open: Bool
    let forced: Bool
    let resource: String
    let toggle: () -> Void

    public init(_ title: String, count: Int, open: Bool, forced: Bool = false, resource: String, toggle: @escaping () -> Void) {
        self.title = title; self.count = count; self.open = open; self.forced = forced; self.resource = resource; self.toggle = toggle
    }

    /// The header's height: a quiet row, shorter than an item row.
    public static let height: CGFloat = 32

    public var body: some View {
        let shown = InactiveFold.isShown(open: open, forced: forced)
        Button { if !forced { toggle() } } label: {
            HStack(spacing: 0) {
                Color.clear.frame(width: OutlineRowMetrics.disclosureCentre - OutlineRowMetrics.disclosureWidth / 2)
                Image(systemName: "chevron.right").font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(p.text2)
                    .rotationEffect(.degrees(shown ? 90 : 0))
                    .frame(width: OutlineRowMetrics.disclosureWidth)
                HStack(spacing: CastleSpace.xs + 2) {
                    Text(title).foregroundStyle(p.text2)
                    Text("\(count)").foregroundStyle(p.text3).monospacedDigit()
                }
                .font(.castle(.caption, .semibold))
                .padding(.leading, CastleSpace.xs)
                Spacer(minLength: 0)
            }
            .frame(height: Self.height)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .padding(.top, CastleSpace.s)
        .help(forced ? "Shown while searching" : (shown ? "Fold \(title.lowercased())" : "Show \(title.lowercased())"))
        .accessibilityLabel("\(title), \(count)")
        .accessibilityValue(shown ? "Open" : "Folded")
        .accessibilityIdentifier(InactiveFold.toggleID(resource))
    }
}

/// The plain line above the header when the page has nothing active ("No container is running."), so a folded page is never blank.
public struct InactiveFoldNoneActive: View {
    let text: String
    let resource: String
    public init(_ text: String, resource: String) { self.text = text; self.resource = resource }
    public var body: some View {
        QuietNote(text)
            .padding(.horizontal, CastleSpace.s).padding(.top, CastleSpace.m)
            .accessibilityIdentifier(InactiveFold.noneActiveID(resource))
    }
}
