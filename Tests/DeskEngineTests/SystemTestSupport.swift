@testable import DeskEngine
import DeskKit
import Foundation

/// Test settings suites. A named suite (`cx.castle.colima-desk.test-…`) lands in ~/Library/Preferences, and cfprefsd writes its empty
/// plist back there seconds after `removePersistentDomain`, too late for any teardown. So a test suite is a plist PATH inside a private
/// /tmp/dk- folder (`<folder>/cx.castle.colima-desk.test-<test>-<8 hex>`): nothing reaches the account's preferences folder.
enum TestDefaults {
    /// A suite inside `folder` (a /tmp/dk- folder: a PrivateHome root); its name says which test made it.
    static func newSuite(in folder: String = PrivateHome.scratchFolder, _ test: String = #function) -> String {
        let tag = test.prefix(while: { $0 != "(" }).filter { $0.isLetter || $0.isNumber || $0 == "_" }
        try? FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
        return folder + "/" + PrivateRun.testSuitePrefix + tag.prefix(60) + "-" + UUID().uuidString.prefix(8).lowercased()
    }

    /// Where a NAMED suite of this name would be stored (CASE_SYSTEM_04 proves the test suites never land there).
    static func accountPlist(_ suite: String) -> String {
        NSHomeDirectory() + "/Library/Preferences/" + (suite as NSString).lastPathComponent + ".plist"
    }

    static func erase(_ suite: String) {
        guard suite.hasPrefix("/tmp/dk-"), !suite.contains("..") else { return }
        SettingsStore.erase(suiteName: suite)
        try? FileManager.default.removeItem(atPath: suite + ".plist")
    }
}

/// A private home for one test: HOME, DOCKER_CONFIG and KUBECONFIG live under it, and its own settings suite. Never the person's real ones.
struct PrivateHome {
    let root: String
    /// The settings suite of the home's adapters; `remove()` erases it.
    let suite: String
    var docker: String { root + "/d" }
    var kube: String { root + "/k" }
    var environment: HostEnvironment {
        HostEnvironment(variables: ["HOME": root, "DOCKER_CONFIG": docker, "KUBECONFIG": kube, "PATH": root + "/bin"], home: root)
    }

    /// A /tmp/dk- folder for suites of tests that have no home of their own.
    static let scratchFolder = "/tmp/dk-sys-suites"

    init(_ test: String = #function) {
        let root = "/tmp/dk-sys-" + UUID().uuidString.prefix(8).lowercased()
        self.root = root
        suite = TestDefaults.newSuite(in: root, test)
        try? FileManager.default.createDirectory(atPath: docker, withIntermediateDirectories: true)
    }

    func remove() {
        try? FileManager.default.removeItem(atPath: root)
        TestDefaults.erase(suite)
    }

    func write(_ text: String, to path: String) {
        try? FileManager.default.createDirectory(atPath: (path as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
        try? text.write(toFile: path, atomically: true, encoding: .utf8)
    }

    func addDockerContext(_ name: String, host: String) {
        let hash = SHA256Hex.hex(name)
        write(#"{"Name":"\#(name)","Metadata":{},"Endpoints":{"docker":{"Host":"\#(host)","SkipTLSVerify":false}}}"#, to: "\(docker)/contexts/meta/\(hash)/meta.json")
    }

    func golden(_ name: String) -> String {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("SystemGolden/\(name)")
        return (try? String(contentsOf: url, encoding: .utf8)) ?? ""
    }

    func adapter(login: any LoginItemControlling = FakeLoginItem(), suite: String? = nil) -> SystemAdapter {
        SystemAdapter(environment: environment, settingsSuite: suite ?? self.suite, loginItem: login)
    }
}

actor FakeLoginItem: LoginItemControlling {
    var state: LoginItemStatus
    var changes = 0
    var refuse = false
    init(_ state: LoginItemStatus = .disabled, refuse: Bool = false) { self.state = state; self.refuse = refuse }
    func status() async -> LoginItemStatus { state }
    func setEnabled(_ enabled: Bool) async throws {
        if refuse { throw NSError(domain: "fake", code: 1) }
        let target: LoginItemStatus = enabled ? .enabled : .disabled
        if state != target { state = target; changes += 1 }
    }
}
