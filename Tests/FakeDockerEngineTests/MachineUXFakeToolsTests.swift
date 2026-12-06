import Foundation
import Testing

/// The fake tools on the machine-UX scenarios: the colima list, the Docker contexts and the engines of each machine.
@Suite(.timeLimit(.minutes(2))) struct MachineUXFakeToolsTests {
    @Test func twoRunningListsBothAndEachEngineAnswersItsOwnContainers() {
        let env = FakeEnv(scenario: "two-running"); defer { env.cleanup() }
        let list = ColimaCLITests.lines(env.colima("list", "--json").out)
        #expect(list.map { $0["name"] as? String } == ["default", "work"] && list.allSatisfy { $0["status"] as? String == "Running" })
        func names(_ profile: String) -> Set<String> {
            let json = RawClient.request("\(env.dir)/colima/\(profile)/docker.sock", "GET", "/containers/json?all=1").json as? [[String: Any]] ?? []
            return Set(json.compactMap { ($0["Names"] as? [String])?.first })
        }
        let main = names("default"), work = names("work")
        #expect(main.count == 20 && work.count == 5 && main.isDisjoint(with: work), "default \(main.count), work \(work.count)")
        let contexts = (try? FileManager.default.contentsOfDirectory(atPath: env.dir + "/docker/contexts/meta")) ?? []
        #expect(contexts.count == 2, "a Docker context for colima and one for colima-work")
    }

    @Test func busy200EngineHas200Containers() {
        let env = FakeEnv(scenario: "busy-200"); defer { env.cleanup() }
        #expect(env.colima("list", "--json").code == 0)
        let json = RawClient.request("\(env.dir)/colima/default/docker.sock", "GET", "/containers/json?all=1").json as? [[String: Any]] ?? []
        #expect(json.count == 200)
        let projects = Set(json.compactMap { ($0["Labels"] as? [String: String])?["com.docker.compose.project"] })
        #expect(projects.count == 12 && json.filter { ($0["Labels"] as? [String: String])?["com.docker.compose.project"] == nil }.count == 32)
    }
}
