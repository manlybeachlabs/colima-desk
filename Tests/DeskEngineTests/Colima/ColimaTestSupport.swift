import DeskKit
import Foundation
import Synchronization
@testable import DeskEngine

/// A recorded colima: answers by the first argument and records every call.
final class ColimaScriptedRunner: ProcessRunning, Sendable {
    struct Call: Equatable, Sendable { var arguments: [String]; var environment: [String: String] }
    typealias Reply = @Sendable ([String]) -> (code: Int32, out: String, err: String)?

    private let calls = Mutex<[Call]>([])
    private let reply: Reply
    private let delay: Duration?

    init(delay: Duration? = nil, reply: @escaping Reply) { self.reply = reply; self.delay = delay }

    var recorded: [[String]] { calls.withLock { $0.map(\.arguments) } }
    var environments: [[String: String]] { calls.withLock { $0.map(\.environment) } }

    func run(executable: URL, arguments: [String], environment: [String: String], timeout: Duration?,
             onStderrLine: (@Sendable (String) -> Void)?) async throws -> ProcessResult {
        calls.withLock { $0.append(Call(arguments: arguments, environment: environment)) }
        if let delay, let timeout, delay > timeout { throw ProcessRunnerError.timedOut }
        let answer = reply(arguments) ?? (0, "", "")
        for line in answer.err.split(separator: "\n") { onStderrLine?(String(line)) }
        return ProcessResult(exitCode: answer.code, stdout: Data(answer.out.utf8), stderr: Data(answer.err.utf8))
    }
}

func colimaGolden(_ name: String) -> String {
    let url = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Golden").appending(path: name)
    return (try? String(contentsOf: url, encoding: .utf8)) ?? ""
}

extension ColimaCLI {
    static func scripted(_ runner: ColimaScriptedRunner, installed: Bool = true, environment: [String: String] = ["PATH": "/usr/bin"]) -> ColimaCLI {
        ColimaCLI(locate: { installed ? URL(filePath: "/opt/homebrew/bin/colima") : nil }, environment: environment, runner: runner)
    }
}

/// Collects progress lines.
final class Lines: Sendable {
    private let box = Mutex<[String]>([])
    func add(_ line: String) { box.withLock { $0.append(line) } }
    var all: [String] { box.withLock { $0 } }
}

/// A private COLIMA_HOME with a colima.yaml per profile (the golden one); removed by `cleanup`.
struct ColimaHome {
    let url: URL
    var environment: [String: String] { ["PATH": "/usr/bin", "COLIMA_HOME": url.path(percentEncoded: false)] }

    init(profiles: [String], yaml: String = colimaGolden("colima.yaml")) throws {
        url = FileManager.default.temporaryDirectory.appending(path: "dk-colima-home-\(UUID().uuidString)")
        for profile in profiles {
            try FileManager.default.createDirectory(at: url.appending(path: profile), withIntermediateDirectories: true)
            try yaml.write(to: url.appending(path: "\(profile)/colima.yaml"), atomically: true, encoding: .utf8)
        }
    }

    func cleanup() { try? FileManager.default.removeItem(at: url) }
}
