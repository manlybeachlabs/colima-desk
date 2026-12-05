import Darwin
import Foundation
import Testing

/// `colima stop` racing `colima list` (the app polls the list while a stop runs). Real Colima never brings a stopping machine back from
/// `list`; the fake did: `list` saw the machine still Running with its daemon already gone and started a new one, so the stop ended with
/// the state Stopped, a live daemon and a stale `dockerd.pid` (the kubernetes-machine-stops flake).
@Suite(.timeLimit(.minutes(3))) struct ColimaStopRaceTests {
    final class Flag: @unchecked Sendable {
        private let lock = NSLock()
        private var value = false
        func set() { lock.lock(); value = true; lock.unlock() }
        var isSet: Bool { lock.lock(); defer { lock.unlock() }; return value }
    }

    @Test func listDuringStopNeverRestartsTheDaemon() {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        let pidPath = env.dir + "/colima/default/dockerd.pid"
        let sockPath = env.dir + "/colima/default/docker.sock"
        var failures: [String] = []
        for round in 0..<10 {
            if round == 0 { #expect(env.colima("list", "--json").code == 0) } else { #expect(env.colima("start").code == 0) }
            let done = Flag()
            let group = DispatchGroup()
            for _ in 0..<3 {
                DispatchQueue.global().async(group: group) {
                    while !done.isSet { _ = env.colima("list", "--json") }
                }
            }
            let stop = env.colima("stop")
            done.set()
            group.wait()
            #expect(stop.code == 0)
            // A list after the stop must not bring the daemon back either.
            _ = env.colima("list", "--json")
            let status = ColimaCLITests.lines(env.colima("list", "--json").out).first?["status"] as? String
            let pidLeft = FileManager.default.fileExists(atPath: pidPath)
            let sockLeft = FileManager.default.fileExists(atPath: sockPath)
            if status != "Stopped" || pidLeft || sockLeft {
                failures.append("round \(round): status \(status ?? "nil"), dockerd.pid left \(pidLeft), docker.sock left \(sockLeft)")
                if let t = try? String(contentsOfFile: pidPath, encoding: .utf8), let pid = Int32(t.trimmingCharacters(in: .whitespacesAndNewlines)) {
                    kill(pid, SIGTERM)
                }
            }
        }
        #expect(failures.isEmpty, "\(failures.joined(separator: "; "))")
    }
}
