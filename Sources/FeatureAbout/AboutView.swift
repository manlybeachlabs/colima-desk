import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The About page (D-041, T15): one calm column, at most 560 pt wide and centred, like Calendar Desk's About. Colima Desk first (owner review 3:
/// the brand kit's icon, name, version and build, What's new, Copy version info, Licences…, what the app is, independent, made by Manly Beach
/// Labs, Website, Source on GitHub, MIT Licence, Report a Problem…), Made by Manly Beach Labs (three buttons), then About Colima (plain words,
/// what is installed, links): the owner's last notes (T3).
public struct AboutPageView: View {
    @Bindable var store: StoreOf<AboutFeature>
    @Environment(\.palette) private var p

    public static let columnWidth: CGFloat = 560
    public static let iconSize: CGFloat = 64

    public init(store: StoreOf<AboutFeature>) { self.store = store }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            // The title in the one toolbar row, in line with every other page's (owner review 1): no subtitle, no buttons.
            CastleScroll {
                VStack(alignment: .leading, spacing: CastleSpace.xl) {
                    header
                    app
                    divider
                    brand       // owner's last notes (T3): Made by Manly Beach Labs right under Colima Desk, above About Colima
                    divider
                    colima
                }
                .frame(maxWidth: Self.columnWidth, alignment: .leading)
                .padding(.horizontal, CastleSpace.pageMargin)
                .padding(.bottom, CastleSpace.xl)
                .frame(maxWidth: .infinity)
            }
        }
        .padding(.top, CastleSpace.l)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .pageToolbar(AboutWords.title, subtitle: nil, resource: "about", newItemWindow: false)
        .toast(store.toast)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-about")
        .task { store.send(.onAppear) }
        .sheet(isPresented: Binding(get: { store.showsLicences }, set: { store.send(.showLicences($0)) })) {
            PaletteRoot {
                LicensesSheetView(store.licences, toggle: { store.send(.toggleLicence($0)) }, close: { store.send(.showLicences(false)) })
            }
        }
    }

    private var divider: some View { Rectangle().fill(p.sep).frame(height: 1) }

    // MARK: Header

    private var header: some View {
        HStack(alignment: .top, spacing: CastleSpace.l) {
            AppIconView(size: Self.iconSize).accessibilityIdentifier("about-app-icon")
            VStack(alignment: .leading, spacing: CastleSpace.xs) {
                Text(AboutWords.appName).font(.castle(.title, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
                HStack(spacing: CastleSpace.s) {
                    Text(store.versionLine).font(.castle(.body)).foregroundStyle(p.text2).textSelection(.enabled)
                        .accessibilityIdentifier("about-version-line")
                    link(.whatsNew)
                }
                // Under the header: Copy version info and Licences (EV2-11: the one About; the app has no updater, so no Check for Updates).
                HStack(spacing: CastleSpace.s) {
                    Button(AboutWords.copyVersionInfo) { store.send(.copyVersionInfoTapped) }
                        .buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                        .accessibilityIdentifier("about-copy-version")
                    Button(AboutWords.licences) { store.send(.showLicences(true)) }
                        .buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                        .accessibilityIdentifier("about-licences")
                }
                .padding(.top, CastleSpace.xs)
            }
        }
    }

    // MARK: Colima Desk (what it is, who makes it, its links)

    private var app: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            Text(AboutWords.appLead).font(.castle(.body)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("about-app-lead")
            Text(AboutWords.appIndependent).font(.castle(.body)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("about-independent")
            Text(AboutWords.appMaker).font(.castle(.body)).foregroundStyle(p.text2)
                .accessibilityIdentifier("about-app-maker")
            HStack(spacing: CastleSpace.s) {
                linkButton(.appWebsite)
                linkButton(.source)
                linkButton(.licence)
                linkButton(.reportProblem)
            }
            .padding(.top, CastleSpace.xs)
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("about-app")
    }

    // MARK: About Colima

    private var colima: some View {
        VStack(alignment: .leading, spacing: CastleSpace.m) {
            heading(AboutWords.colimaHeading, id: "about-colima-heading")
            Text(AboutWords.colimaLead).font(.castle(.body)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("about-colima-lead")
            VStack(alignment: .leading, spacing: CastleSpace.s) {
                ForEach(Array(AboutWords.colimaPoints.enumerated()), id: \.offset) { _, point in
                    HStack(alignment: .firstTextBaseline, spacing: CastleSpace.s) {
                        Text("•").foregroundStyle(p.text2)
                        Text(point).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                    }
                    .font(.castle(.body))
                }
            }
            installed
            HStack(spacing: CastleSpace.s) {
                linkButton(.colimaGitHub)
                linkButton(.colimaDocs)
                linkButton(.lima)
            }
        }
    }

    /// The quiet table of what is installed: a name and its version (or "Not installed") per row.
    private var installed: some View {
        FormGroup(AboutWords.installedHeading) {
            if store.tools.isEmpty {
                FormRow(AboutFeature.InstalledTool.Name.colima.title, divider: false, labelWidth: 160) {
                    Text("…").font(.castle(.body)).foregroundStyle(p.text2)
                }
            }
            ForEach(Array(store.tools.enumerated()), id: \.element.id) { index, tool in
                FormRow(tool.name.title, divider: index < store.tools.count - 1, labelWidth: 160) {
                    Text(tool.versionText).font(.castle(.body)).monospacedDigit()
                        .foregroundStyle(tool.version == nil ? p.text2 : p.text).textSelection(.enabled)
                        .accessibilityIdentifier("about-tool-\(tool.name.rawValue)")
                }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("about-installed")
    }

    // MARK: Made by Manly Beach Labs

    private var brand: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            heading(AboutWords.brandHeading, id: "about-brand-heading")
            Text(AboutWords.brandLine).font(.castle(.body)).foregroundStyle(p.text2)
            HStack(spacing: CastleSpace.s) {
                linkButton(.website)
                linkButton(.x)
                linkButton(.github)
            }
            .padding(.top, CastleSpace.xs)
        }
    }

    // MARK: Pieces

    private func heading(_ text: String, id: String) -> some View {
        Text(text).font(.castle(.callout, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader).accessibilityIdentifier(id)
    }

    /// A text link (What's new).
    private func link(_ link: AboutFeature.Link) -> some View {
        Button(link.title) { store.send(.linkTapped(link)) }
            .buttonStyle(.castle(.plain, size: .small)).fixedSize()
            .help(linkTooltip(link.url))
            .accessibilityIdentifier(link.accessibilityID)
    }

    /// A small bordered button that opens a page (Colima on GitHub, Website ...).
    private func linkButton(_ link: AboutFeature.Link) -> some View {
        Button(link.title) { store.send(.linkTapped(link)) }
            .buttonStyle(.castle(.secondary, size: .small)).fixedSize()
            .help(linkTooltip(link.url))
            .accessibilityIdentifier(link.accessibilityID)
    }
}
