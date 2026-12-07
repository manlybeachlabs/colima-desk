import CastleDesign
import ComposableArchitecture
import DeskKit
import Foundation

/// The About page (D-041, T15; owner review 3): Colima Desk first (its icon, version and build, what it is, independent, made by Manly Beach
/// Labs, Website, Source on GitHub, MIT Licence, Report a Problem…, Copy version info, Licences…), Colima in plain words with the
/// versions installed and links to Colima and Lima, and Manly Beach Labs (Website, Follow on X, GitHub). Links open in the browser through
/// `HostClient`; the brand links carry the utm_ tags of `BrandLinks` (campaign about), Colima's and Lima's none. The app sends nothing.
@Reducer
public struct AboutFeature: Sendable {
    /// One program the page lists with its version.
    public struct InstalledTool: Equatable, Sendable, Identifiable {
        public enum Name: String, Equatable, Sendable, CaseIterable {
            case colima, lima, docker, krunkit
            public var title: String {
                switch self {
                case .colima: "Colima"
                case .lima: "Lima"
                case .docker: "Docker command"
                case .krunkit: "Krunkit"
                }
            }
        }

        public var name: Name
        /// The version; nil: not installed.
        public var version: String?
        public var id: Name { name }
        public init(_ name: Name, version: String?) { self.name = name; self.version = version }

        /// "0.10.3", or "Not installed".
        public var versionText: String { version ?? AboutWords.notInstalled }
    }

    /// The links the page opens.
    public enum Link: String, CaseIterable, Equatable, Sendable {
        case whatsNew, appWebsite, source, licence, reportProblem, colimaGitHub, colimaDocs, lima, website, x, github

        public var url: URL {
            switch self {
            case .whatsNew: BrandLinks.aboutWhatsNew
            case .appWebsite: BrandLinks.aboutAppWebsite
            case .source: BrandLinks.aboutGitHub
            case .licence: BrandLinks.aboutLicence
            case .reportProblem: BrandLinks.aboutReportProblem
            case .colimaGitHub: ColimaLinks.github
            case .colimaDocs: ColimaLinks.docs
            case .lima: ColimaLinks.lima
            case .website: BrandLinks.aboutWebsite
            case .x: BrandLinks.aboutX
            case .github: BrandLinks.aboutMakerGitHub
            }
        }

        public var title: String {
            switch self {
            case .whatsNew: AboutWords.whatsNew
            case .appWebsite: "Website"
            case .source: "Source on GitHub"
            case .licence: "MIT Licence"
            case .reportProblem: "Report a Problem…"
            case .colimaGitHub: "Colima on GitHub"
            case .colimaDocs: "Colima documentation"
            case .lima: "Lima"
            case .website: "Website"
            case .x: "Follow on X"
            case .github: "GitHub"
            }
        }

        /// The accessibility id: `about-colima-github`, `about-brand-website` ...
        public var accessibilityID: String {
            switch self {
            case .whatsNew: "about-whats-new"
            case .appWebsite: "about-app-website"
            case .source: "about-app-source"
            case .licence: "about-app-licence"
            case .reportProblem: "about-app-report"
            case .colimaGitHub: "about-colima-github"
            case .colimaDocs: "about-colima-docs"
            case .lima: "about-lima"
            case .website: "about-brand-website"
            case .x: "about-brand-x"
            case .github: "about-brand-github"
            }
        }
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public enum Load: Equatable, Sendable { case idle, loading, loaded }

        public var load: Load = .idle
        /// "0.2.0 (12)"; empty until read.
        public var appVersion: String = ""
        public var macOSVersion: String = ""
        /// The Colima version; nil: not installed (or not read yet).
        public var colimaVersion: String?
        /// The programs the app has read, in the order of `InstalledTool.Name` (only those read: a program the app cannot read yet is
        /// left out rather than shown with a made-up value).
        public var tools: [InstalledTool] = []
        public var toast: String?
        /// The Licences sheet (EV2-11: the one About has them; Settings has no About tab).
        public var showsLicences = false
        public var licences = LicensesSheetModel(rows: AboutLicences.rows)

        public init() {}

        /// "Version 0.2.0 (12) · Free and open source (MIT)".
        public var versionLine: String { AboutWords.versionLine(appVersion) }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case versionsLoaded(app: String, macOS: String, tools: [InstalledTool])
        case linkTapped(Link)
        case copyVersionInfoTapped
        case toastCleared
        case showLicences(Bool)
        case toggleLicence(String)
    }

    private enum CancelID { case toast }

    @Dependency(\.diagnosticsClient) var diagnostics
    @Dependency(\.machinesClient) var machinesClient
    @Dependency(\.engineClient) var engineClient
    @Dependency(\.hostClient) var host
    @Dependency(\.continuousClock) var clock

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                guard state.load == .idle else { return .none }
                state.load = .loading
                let diagnostics = diagnostics, machinesClient = machinesClient, engineClient = engineClient
                return .run { send in
                    let colima = try? await machinesClient.version()
                    let capability = await engineClient.capability(false)
                    var tools = [InstalledTool(.colima, version: colima)]
                    // The docker command from the tool report (D-040) and Krunkit from the engine capability (D-039); neither is listed
                    // while the engine was not checked (tests, previews). A tool found without a readable version says "Installed".
                    if capability.missing != .notChecked {
                        let report = await engineClient.tools()
                        tools.append(InstalledTool(.docker, version: report.found[.docker].map { $0.version ?? AboutWords.installed }))
                        tools.append(InstalledTool(.krunkit, version: capability.krunkitVersion))
                    }
                    await send(.versionsLoaded(app: diagnostics.appVersion(), macOS: diagnostics.macOSVersion(), tools: tools))
                }

            case let .versionsLoaded(app, macOS, tools):
                state.load = .loaded
                state.appVersion = app
                state.macOSVersion = macOS
                state.tools = tools
                state.colimaVersion = tools.first { $0.name == .colima }?.version
                return .none

            case let .linkTapped(link):
                let host = host, url = link.url
                return .run { _ in await host.openURL(url) }

            case .copyVersionInfoTapped:
                let text = Diagnostics.versionLines(app: state.appVersion, macOS: state.macOSVersion, colima: state.colimaVersion)
                    .joined(separator: "\n") + "\n"
                let host = host
                state.toast = AboutWords.copied
                return .merge(
                    .run { _ in await host.copy(text) },
                    .run { [clock] send in
                        try await clock.sleep(for: .seconds(3))
                        await send(.toastCleared)
                    }
                    .cancellable(id: CancelID.toast, cancelInFlight: true)
                )

            case .toastCleared:
                state.toast = nil
                return .none

            case let .showLicences(show):
                state.showsLicences = show
                return .none

            case let .toggleLicence(name):
                state.licences.toggle(name)
                return .none
            }
        }
    }
}

/// The open source parts the Licences sheet lists (the full texts are in THIRD-PARTY-NOTICES): every package of Package.resolved.
public enum AboutLicences {
    public static let rows: [LicensesRow] = [
        ("Colima", "MIT"), ("Lima", "Apache-2.0"), ("The Composable Architecture", "MIT"), ("SwiftTerm", "MIT"), ("Sparkle", "MIT"),
        ("swift-argument-parser", "Apache-2.0"), ("colima-desktop", "MIT"),
        // The rest of Package.resolved (THIRD-PARTY-NOTICES lists the same packages with their copyright).
        ("combine-schedulers", "MIT"), ("swift-case-paths", "MIT"), ("swift-clocks", "MIT"), ("swift-collections", "Apache-2.0"),
        ("swift-concurrency-extras", "MIT"), ("swift-custom-dump", "MIT"), ("swift-dependencies", "MIT"), ("swift-identified-collections", "MIT"),
        ("swift-issue-reporting", "MIT"), ("swift-navigation", "MIT"), ("swift-perception", "MIT"), ("swift-sharing", "MIT"), ("swift-syntax", "Apache-2.0"),
    ].map { LicensesRow(name: $0.0, licence: $0.1, text: "Licensed under the \($0.1) licence. The full text is in the THIRD-PARTY-NOTICES file shipped with the app.") }
}
