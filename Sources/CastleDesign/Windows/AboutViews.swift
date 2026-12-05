import SwiftUI

// The About window (copied in shape from Castle's `AboutView`; no licence line, no channel): icon, name, tagline, version, two buttons and two links. 420 points wide so no word breaks.

public enum AboutWords {
    public static let windowTitle = "About Colima Desk"
    public static func version(release: String, build: String) -> String { "Version \(release) (build \(build))" }
    public static let checkForUpdates = "Check for Updates…"
    public static let licences = "Licences"
}

public struct AboutModel: Equatable, Sendable {
    public var name: String
    public var tagline: String
    public var release: String
    public var build: String
    public var symbol: String
    public var links: [AboutLink]
    public var hasLicences: Bool
    public init(name: String = "Colima Desk", tagline: String = "A desk for your containers.", release: String, build: String, symbol: String = "shippingbox", links: [AboutLink] = [], hasLicences: Bool = true) {
        self.name = name; self.tagline = tagline; self.release = release; self.build = build; self.symbol = symbol; self.links = links; self.hasLicences = hasLicences
    }
    public var versionLine: String { AboutWords.version(release: release, build: build) }
}

public struct AboutLink: Equatable, Sendable, Identifiable {
    public var title: String
    public var url: URL
    public var id: String { title }
    public init(_ title: String, _ url: URL) { self.title = title; self.url = url }
}

public struct AboutActions {
    public var checkForUpdates: () -> Void = {}
    public var licences: () -> Void = {}
    public var open: (URL) -> Void = { _ in }
    public var close: () -> Void = {}
    public init() {}
}

public struct AboutView: View {
    @Environment(\.palette) private var p
    let model: AboutModel
    let actions: AboutActions
    public static let width: CGFloat = 420
    public init(_ model: AboutModel, actions: AboutActions = AboutActions()) { self.model = model; self.actions = actions }
    public var body: some View {
        VStack(spacing: 0) {
            Image(systemName: model.symbol).font(.system(size: 44)).foregroundStyle(p.accentInk)
                .frame(width: 96, height: 96).background(RoundedRectangle(cornerRadius: CastleRadius.tile(96), style: .continuous).fill(p.accentSoft)).accessibilityHidden(true)
            Text(model.name).font(.castle(.largeTitle, .semibold)).foregroundStyle(p.text).padding(.top, CastleSpace.s).accessibilityAddTraits(.isHeader)
            Text(model.tagline).font(.castle(.body)).foregroundStyle(p.text).lineLimit(1).padding(.top, CastleSpace.xs)
            Text(model.versionLine).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1).padding(.top, CastleSpace.s).textSelection(.enabled).accessibilityIdentifier("about-version")
            HStack(spacing: CastleSpace.s) {
                Button(AboutWords.checkForUpdates) { actions.checkForUpdates() }.buttonStyle(.castle(.secondary, size: .small)).lineLimit(1).fixedSize().accessibilityIdentifier("about-updates")
                Button(AboutWords.licences) { actions.licences() }.buttonStyle(.castle(.secondary, size: .small)).lineLimit(1).fixedSize().disabled(!model.hasLicences).accessibilityIdentifier("about-licences")
            }
            .padding(.top, CastleSpace.xl)
            HStack(spacing: CastleSpace.m) {
                ForEach(model.links) { link in
                    Button(link.title) { actions.open(link.url) }.buttonStyle(.castle(.plain, size: .small)).font(.castle(.caption)).lineLimit(1).fixedSize()
                        .accessibilityHint(link.url.absoluteString).accessibilityIdentifier("about-link-\(link.title)")
                }
            }
            .padding(.top, CastleSpace.xl)
            Button("") { actions.close() }.keyboardShortcut(.cancelAction).opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
        }
        .padding(.horizontal, CastleSpace.xxl).padding(.vertical, CastleSpace.xl)
        .frame(width: Self.width).background(p.page)
        .accessibilityElement(children: .contain).accessibilityIdentifier("about")
    }
}
