import DeskFakes
import DeskKit
import Foundation
import Testing

/// The fixtures of the machine-UX review: two machines running with containers each, and 200 containers.
@Suite struct MachineUXScenarioTests {
    @Test func twoRunningHasTwoRunningMachinesWithDifferentContainers() async throws {
        let world = World(scenario: .twoRunning, delay: .zero)
        let machines = try await world.clients.machines.list()
        #expect(machines.map(\.name) == ["default", "work"] && machines.allSatisfy { $0.status == .running })
        let main = try await world.clients.containers.list(machine: "default")
        let work = try await world.clients.containers.list(machine: "work")
        #expect(main.count == 20 && work.count == 5)
        #expect(Set(main.map(\.name)).isDisjoint(with: Set(work.map(\.name))))
        let contexts = try await world.clients.context.dockerContexts().map(\.name)
        #expect(contexts.contains("colima") && contexts.contains("colima-work"))
    }

    @Test func busy200HasTwoHundredContainersIn12ProjectsAndLooseOnes() async throws {
        let world = World(scenario: .busy200, delay: .zero)
        let all = try await world.clients.containers.list(machine: "default")
        #expect(all.count == 200)
        #expect(Set(all.compactMap(\.composeProject)).count == 12)
        #expect(all.filter { $0.composeProject == nil }.count == 32)
        #expect(Set(all.map(\.id)).count == 200, "ids are unique")
        #expect(all.contains { $0.state == .exited } && all.contains { $0.state == .paused })
    }

    @Test func everyScenarioNameIsKnown() {
        for name in ["two-running", "busy-200"] { #expect(Scenario(rawValue: name) != nil) }
    }
}
