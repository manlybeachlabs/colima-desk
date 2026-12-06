import ComposableArchitecture
import ConcurrencyExtras
import DeskKit
import Foundation
import Testing
@testable import FeatureAbout

@MainActor
private func makeStore(_ state: AboutFeature.State = AboutFeature.State(), _ configure: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<AboutFeature> {
    TestStore(initialState: state) { AboutFeature() } withDependencies: {
        $0.diagnosticsClient.appVersion = { "0.2.0 (12)" }
        $0.diagnosticsClient.macOSVersion = { "26.1.0" }
        $0.continuousClock = ImmediateClock()
        configure(&$0)
    }
}

@MainActor
struct AboutFeatureTests {
    /// about-S02: the versions load once: the app's, macOS's, Colima's, the docker command's (tool report) and Krunkit's (engine capability).
    @Test func CASE_ABOUT_02_versionsLoaded() async {
        let store = makeStore {
            $0.machinesClient.version = { "0.10.3" }
            $0.engineClient = .constant(.eligible)
        }
        await store.send(.onAppear) { $0.load = .loading }
        let tools: [AboutFeature.InstalledTool] = [.init(.colima, version: "0.10.3"), .init(.docker, version: "28.5.1"), .init(.krunkit, version: "1.3.2")]
        await store.receive(.versionsLoaded(app: "0.2.0 (12)", macOS: "26.1.0", tools: tools)) {
            $0.load = .loaded
            $0.appVersion = "0.2.0 (12)"
            $0.macOSVersion = "26.1.0"
            $0.colimaVersion = "0.10.3"
            $0.tools = tools
        }
        #expect(store.state.versionLine == "Version 0.2.0 (12) · Free and open source (MIT)")
        #expect(store.state.tools.map(\.versionText) == ["0.10.3", "28.5.1", "1.3.2"])
        // Shown again: nothing is read twice.
        await store.send(.onAppear)
    }

    /// about-S03: a missing tool reads "Not installed", never a made-up version; an unchecked engine lists no Krunkit row.
    @Test func CASE_ABOUT_03_missingTool() async {
        let store = makeStore {
            $0.machinesClient.version = { throw DeskError.colimaNotInstalled }
            $0.engineClient = EngineClient(capability: { _ in EngineCapability(missing: .colima) }, installKrunkit: { AsyncThrowingStream { $0.finish() } },
                                           tools: { ToolReport(found: [:], krunkitEligible: true) })
        }
        await store.send(.onAppear) { $0.load = .loading }
        let tools: [AboutFeature.InstalledTool] = [.init(.colima, version: nil), .init(.docker, version: nil), .init(.krunkit, version: nil)]
        await store.receive(.versionsLoaded(app: "0.2.0 (12)", macOS: "26.1.0", tools: tools)) {
            $0.load = .loaded
            $0.appVersion = "0.2.0 (12)"
            $0.macOSVersion = "26.1.0"
            $0.tools = tools
        }
        #expect(store.state.tools.map(\.versionText) == ["Not installed", "Not installed", "Not installed"])

        let unchecked = makeStore {
            $0.machinesClient.version = { "0.10.3" }
            $0.engineClient = .constant(.notChecked)
        }
        unchecked.exhaustivity = .off
        await unchecked.send(.onAppear)
        await unchecked.skipReceivedActions()
        #expect(unchecked.state.tools.map(\.name) == [.colima])
    }

    /// about-S04: Copy version info copies the app, macOS and Colima versions (the Help menu's diagnostics head) and toasts.
    @Test func CASE_ABOUT_04_copyVersionInfo() async {
        let copied = LockIsolated<[String]>([])
        var state = AboutFeature.State()
        state.load = .loaded
        state.appVersion = "0.2.0 (12)"
        state.macOSVersion = "26.1.0"
        state.colimaVersion = "0.10.3"
        let store = makeStore(state) { $0.hostClient.copy = { text in copied.withValue { $0.append(text) } } }
        await store.send(.copyVersionInfoTapped) { $0.toast = AboutWords.copied }
        await store.receive(.toastCleared) { $0.toast = nil }
        #expect(copied.value == ["Colima Desk 0.2.0 (12)\nmacOS 26.1.0\nColima 0.10.3\n"])
        #expect(Diagnostics.text(app: "0.2.0 (12)", macOS: "26.1.0", colima: "0.10.3", docker: nil, machines: []).hasPrefix(copied.value[0]))
    }

    /// about-S05: each link opens its page in the browser: brand links tagged (campaign about), Colima's and Lima's untagged.
    @Test func CASE_ABOUT_05_linksOpen() async {
        let opened = LockIsolated<[URL]>([])
        let store = makeStore { $0.hostClient.openURL = { url in opened.withValue { $0.append(url) } } }
        for link in AboutFeature.Link.allCases { await store.send(.linkTapped(link)) }
        #expect(opened.value.map(\.absoluteString) == [
            "https://github.com/manlybeachlabs/colima-desk/releases?utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content=whats_new",
            "https://github.com/abiosoft/colima",
            "https://colima.run/docs/",
            "https://lima-vm.io",
            "https://manlybeachlabs.com/?utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content=website",
            "https://x.com/manlybeachlabs?utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content=x",
            "https://github.com/manlybeachlabs/colima-desk?utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content=github",
        ])
        #expect(AboutFeature.Link.allCases.map(\.title) == ["What's new", "Colima on GitHub", "Colima documentation", "Lima", "Website", "Follow on X", "GitHub"])
        #expect(Set(AboutFeature.Link.allCases.map(\.accessibilityID)).count == AboutFeature.Link.allCases.count)
    }

    /// about-S06: the brand in one place; every brand link, golden (as Calendar Desk's `--brand-links` test).
    @Test func CASE_ABOUT_06_brandLinksGolden() {
        #expect(Brand.name == "Manly Beach Labs")
        #expect(Brand.license == "MIT")
        let golden = """
        about.website https://manlybeachlabs.com/?utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content=website
        about.x https://x.com/manlybeachlabs?utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content=x
        about.github https://github.com/manlybeachlabs/colima-desk?utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content=github
        about.whats-new https://github.com/manlybeachlabs/colima-desk/releases?utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content=whats_new
        help.help https://github.com/manlybeachlabs/colima-desk?utm_source=colima-desk&utm_medium=app&utm_campaign=help&utm_content=github
        help.report-bug https://github.com/manlybeachlabs/colima-desk/issues/new?labels=bug&utm_source=colima-desk&utm_medium=app&utm_campaign=help&utm_content=github
        help.request-feature https://github.com/manlybeachlabs/colima-desk/issues/new?labels=enhancement&utm_source=colima-desk&utm_medium=app&utm_campaign=help&utm_content=github
        """
        #expect(BrandLinks.all.map { "\($0.id) \($0.url.absoluteString)" }.joined(separator: "\n") == golden)
        #expect(BrandLinks.all.allSatisfy { $0.followsConvention })
        #expect(Set(BrandLinks.all.map(\.id)).count == BrandLinks.all.count)
        // Colima's and Lima's links are not ours: no tags.
        #expect([ColimaLinks.github, ColimaLinks.docs, ColimaLinks.lima].allSatisfy { $0.query == nil })
        #expect(linkTooltip(BrandLinks.aboutWebsite) == "manlybeachlabs.com/")
        // A test build's override still wins for the project's links.
        let override = URL(string: "https://example.com/desk")!
        #expect(BrandLinks.helpIssue(label: "bug", project: override).absoluteString
            == "https://example.com/desk/issues/new?labels=bug&utm_source=colima-desk&utm_medium=app&utm_campaign=help&utm_content=github")
        #expect(Brand.projectOverride(info: [Brand.projectOverrideKey: ""]) == nil)
    }

    /// about-S07: the words (Colima explained, the independence line, the maker's line), no other company named.
    @Test func CASE_ABOUT_07_words() {
        #expect(AboutWords.colimaHeading == "About Colima")
        #expect(AboutWords.brandHeading == "Made by Manly Beach Labs")
        #expect(AboutWords.brandLine == "More free apps for your Mac.")
        #expect(AboutWords.independent == "Colima Desk is an independent app, not made by the Colima project.")
        #expect(AboutWords.colimaLead.contains("colima list"))
        #expect(AboutWords.colimaPoints.count == 3)
        #expect(([AboutWords.colimaLead] + AboutWords.colimaPoints).allSatisfy { $0.hasSuffix(".") })
        #expect(AboutFeature.InstalledTool.Name.allCases.map(\.title) == ["Colima", "Lima", "Docker command", "Krunkit"])
    }

    /// about-S08: the surfaces exist (light and dark are drawn by the sheet), with the ids the gate reads.
    @Test func CASE_ABOUT_08_surfaces() {
        #expect(AboutSurfaces.surfaces.map(\.id) == ["about.about", "about.about-large", "about.about-no-colima", "about.about-loading", "about.about-copied", "about.licences-sheet"])
    }

    /// EV2-11: the one About opens Licences under its header (moved from the Settings About tab); Done closes it.
    @Test func CASE_ABOUT_09_licences() async {
        let store = TestStore(initialState: AboutFeature.State()) { AboutFeature() }
        await store.send(.showLicences(true)) { $0.showsLicences = true }
        await store.send(.toggleLicence("Lima")) { $0.licences.expanded = ["Lima"] }
        await store.send(.toggleLicence("Lima")) { $0.licences.expanded = [] }
        await store.send(.showLicences(false)) { $0.showsLicences = false }
        #expect(AboutWords.licences == "Licences…")
    }

    /// Every SwiftPM package the app is built with has its row in About > Licences.
    @Test func CASE_ABOUT_09_licencesListEveryPackage() throws {
        let resolved = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Package.resolved")
        let json = try JSONSerialization.jsonObject(with: Data(contentsOf: resolved)) as? [String: Any]
        let pins = (json?["pins"] as? [[String: Any]] ?? []).compactMap { $0["identity"] as? String }
        let names = Set(AboutLicences.rows.map { $0.name.lowercased() })
        let aliases = ["swift-composable-architecture": "the composable architecture"]
        #expect(!pins.isEmpty)
        for pin in pins { #expect(names.contains(aliases[pin] ?? pin), "missing \(pin)") }
    }
}
