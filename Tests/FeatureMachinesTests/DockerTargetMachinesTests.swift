import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureMachines

/// T7 on the Machines page (docs/test-cases-docker-target.md).
@MainActor
@Suite(.serialized)
struct DockerTargetMachinesTests {
    /// CASE-DTGT-15: the detail says the chosen stopped machine waits (Start, never Use); its delete confirmation says where docker goes;
    /// another machine says neither; the banner never names another app.
    @Test func CASE_DTGT_15_detailAndDeleteWords() {
        withDependencies { $0.defaultInMemoryStorage = InMemoryStorage() } operation: {
            @Shared(.dockerTarget) var target: DockerTarget?
            @Shared(.dockerChoice) var choice: String?
            $choice.withLock { $0 = "colima" }
            $target.withLock { $0 = DockerTarget(contextName: "colima", chosen: "colima", contexts: ["default", "colima"]) }
            let off = Machine(name: "default", status: .stopped), work = Machine(name: "work", status: .stopped)
            var state = MachinesFeature.State(load: .loaded, machines: [off, work])
            #expect(state.dockerWaitingLine(off) == "default is stopped. docker commands wait for it.")
            #expect(state.dockerWaitingLine(work) == nil)
            #expect(state.dockerWaitingLine(Machine(name: "default", status: .running)) == nil)
            #expect(state.deleteDockerLine("default")?.contains("after the delete they don't use Colima until you pick another machine") == true)
            #expect(state.deleteDockerLine("work") == nil)
            state.busy.insert("default")                       // starting from the page: no waiting line
            #expect(state.dockerWaitingLine(off) == nil)
            $target.withLock { $0 = DockerTarget(contextName: "orbstack") }
            state.useForDocker = "default"
            #expect(state.useForDockerLine == "default is running. docker commands in Terminal don't use Colima.")
        }
    }
}
