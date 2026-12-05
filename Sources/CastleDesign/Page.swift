import SwiftUI

// MARK: Page frame

/// The frame of a page: the title row (a title, an optional subtitle such as "Containers · 5 running", trailing toolbar controls) and the page's body in a scrolling column under it.
/// `PageFrame("Containers", subtitle: "5 running") { toolbar buttons } content: { rows }`.
public struct PageFrame<Controls: View, Content: View>: View {
    @Environment(\.palette) private var p
    let title: String
    let subtitle: String?
    let controls: Controls
    let content: Content

    public init(_ title: String, subtitle: String? = nil, @ViewBuilder controls: () -> Controls = { EmptyView() }, @ViewBuilder content: () -> Content) {
        self.title = title; self.subtitle = subtitle; self.controls = controls(); self.content = content()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageTitleRow(title, subtitle: subtitle) { controls }
            CastleScroll { content.frame(maxWidth: .infinity, alignment: .topLeading).padding(.horizontal, CastleSpace.pageMargin).padding(.bottom, CastleSpace.xl) }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
    }
}

/// The title row alone: a title (a header for a screen reader), a grey subtitle under it, and the trailing controls on the right.
public struct PageTitleRow<Controls: View>: View {
    @Environment(\.palette) private var p
    let title: String
    let subtitle: String?
    let controls: Controls
    public init(_ title: String, subtitle: String? = nil, @ViewBuilder controls: () -> Controls = { EmptyView() }) { self.title = title; self.subtitle = subtitle; self.controls = controls() }
    public var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: CastleSpace.m) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.castle(.title, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle).accessibilityAddTraits(.isHeader)
                if let subtitle { Text(subtitle).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1) }
            }
            Spacer(minLength: CastleSpace.m)
            HStack(spacing: CastleSpace.s) { controls }
        }
        .padding(.horizontal, CastleSpace.pageMargin).padding(.top, CastleSpace.l).padding(.bottom, CastleSpace.m)
    }
}

/// A grey sentence under a list.
public struct QuietNote: View {
    @Environment(\.palette) private var p
    let text: String
    public init(_ text: String) { self.text = text }
    public var body: some View { Text(text).font(.castle(.body)).foregroundStyle(p.text2).frame(maxWidth: .infinity, alignment: .leading) }
}

/// A card with rows in it, hairlines between them left to the rows.
public struct RowsCard<Content: View>: View {
    let content: Content
    public init(@ViewBuilder content: () -> Content) { self.content = content() }
    public var body: some View {
        VStack(alignment: .leading, spacing: 0) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
            .background { CardBackground() }
            .clipShape(RoundedRectangle(cornerRadius: CastleRadius.card, style: .continuous))
    }
}

// MARK: Toast

/// The toast at the foot of the page: a capsule with one line, shown while `text` is not nil.
public struct ToastOverlay: ViewModifier {
    @Environment(\.palette) private var p
    let text: String?
    public func body(content: Content) -> some View {
        content.overlay(alignment: .bottom) {
            if let text {
                Text(text).font(.castle(.body)).foregroundStyle(p.text).padding(.horizontal, CastleSpace.l).padding(.vertical, CastleSpace.s)
                    .background(Capsule().fill(p.card)).overlay(Capsule().strokeBorder(p.sep)).padding(.bottom, CastleSpace.xl)
                    .accessibilityAddTraits(.updatesFrequently).accessibilityIdentifier("toast").transition(.opacity)
            }
        }.animation(.easeOut(duration: 0.15), value: text)
    }
}

extension View {
    /// Shows a toast at the foot of this view while `text` is not nil.
    public func toast(_ text: String?) -> some View { modifier(ToastOverlay(text: text)) }
}

// MARK: Empty state

/// The page beside a list that has nothing in it: a title, one sentence and an optional filled button (`EmptyList` holds the default words).
public enum EmptyList {
    public static let title = "Nothing here yet"
    public static let sentence = "Start one and it shows up here."
}

public struct EmptyListView: View {
    @Environment(\.palette) private var p
    let title: String
    let sentence: String
    let button: String?
    let action: () -> Void
    public init(title: String = EmptyList.title, sentence: String = EmptyList.sentence, button: String? = nil, action: @escaping () -> Void = {}) {
        self.title = title; self.sentence = sentence; self.button = button; self.action = action
    }
    public var body: some View {
        VStack(spacing: CastleSpace.m) {
            Text(title).font(.castle(.title, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
            Text(sentence).font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
            if let button { Button(button, action: action).buttonStyle(.castle(.primary, size: .big)).fixedSize().padding(.top, CastleSpace.xs) }
        }
        .padding(CastleSpace.pageMargin)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(p.page)
        .accessibilityElement(children: .contain)
    }
}
