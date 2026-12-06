import Darwin
import Foundation
import Testing

/// fake-colima writes the host agent's pid file Colima Desk reads for the machine Stats tab (`<COLIMA_HOME>/_lima/colima/ha.pid`): the pid of a
/// live harmless process of the running fake machine (its fake-dockerd), removed when the machine stops (parity M2, CASE-COLIMA-36).
@Suite(.timeLimit(.minutes(2))) struct ColimaHostAgentPidTests {
    @Test func CASE_COLIMA_36_fakeWritesALiveHostAgentPid() {
        let env = FakeEnv(scenario: "busy-20"); defer { env.cleanup() }
        let haPid = env.dir + "/colima/_lima/colima/ha.pid"
        #expect(env.colima("list", "--json").code == 0)
        let text = (try? String(contentsOfFile: haPid, encoding: .utf8)) ?? ""
        let pid = Int32(text.trimmingCharacters(in: .whitespacesAndNewlines))
        #expect(pid != nil && kill(pid ?? 0, 0) == 0, "ha.pid names a live process")
        #expect(env.colima("stop").code == 0)
        #expect(!FileManager.default.fileExists(atPath: haPid))
        #expect(env.colima("start").code == 0)
        #expect(FileManager.default.fileExists(atPath: haPid))
    }
}
