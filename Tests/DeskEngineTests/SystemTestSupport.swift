import CryptoKit
import DeskEngine
import DeskKit
import Foundation

/// A private home for one test: HOME, DOCKER_CONFIG and KUBECONFIG live under it. Never the person's real ones.
struct PrivateHome {
    let root: String
    var docker: String { root + "/d" }
    var kube: String { root + "/k" }
    var environment: HostEnvironment {
        HostEnvironment(variables: ["HOME": root, "DOCKER_CONFIG": docker, "KUBECONFIG": kube, "PATH": root + "/bin"], home: root)
    }

    init() {
        root = "/tmp/dk-sys-" + UUID().uuidString.prefix(8).lowercased()
        try? FileManager.default.createDirectory(atPath: docker, withIntermediateDirectories: true)
    }

    func remove() { try? FileManager.default.removeItem(atPath: root) }

    func write(_ text: String, to path: String) {
        try? FileManager.default.createDirectory(atPath: (path as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
        try? text.write(toFile: path, atomically: true, encoding: .utf8)
    }

    func addDockerContext(_ name: String, host: String) {
        let hash = SHA256.hash(data: Data(name.utf8)).map { String(format: "%02x", $0) }.joined()
        write(#"{"Name":"\#(name)","Metadata":{},"Endpoints":{"docker":{"Host":"\#(host)","SkipTLSVerify":false}}}"#, to: "\(docker)/contexts/meta/\(hash)/meta.json")
    }

    func golden(_ name: String) -> String {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("SystemGolden/\(name)")
        return (try? String(contentsOf: url, encoding: .utf8)) ?? ""
    }

    func adapter(login: any LoginItemControlling = FakeLoginItem(), suite: String? = nil) -> SystemAdapter {
        SystemAdapter(environment: environment, settingsSuite: suite ?? "cx.castle.colima-desk.test-" + UUID().uuidString, loginItem: login)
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
