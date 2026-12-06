import DeskKit
import Foundation
import Testing

/// The step rule shared by the live queue and the in-process fake (ux-r1-create-01, -03).
@Suite struct OperationStepsTests {
    let t = Date(timeIntervalSince1970: 100)

    @Test func planNamesTheStepsOfEachKind() {
        #expect([OperationStep].plan(.create).map(\.step) == [.download, .vm, .docker])
        #expect([OperationStep].plan(.create, kubernetes: true, activate: true).map(\.step) == [.download, .vm, .docker, .kubernetes, .dockerCommands])
        #expect([OperationStep].plan(.start).map(\.step) == [.vm, .docker])
        #expect([OperationStep].plan(.stop).isEmpty)
    }

    @Test func beginMarksEarlierStepsDoneAndAddsMissingOnes() {
        var steps = [OperationStep].plan(.create)
        steps.begin(.vm, at: t)
        #expect(steps.map(\.status) == [.done, .running, .waiting])
        steps.begin(.kubernetes, at: t)
        #expect(steps.map(\.step) == [.download, .vm, .docker, .kubernetes])
        #expect(steps.map(\.status) == [.done, .done, .done, .running])
        steps.fail(at: t)
        #expect(steps.last?.status == .failed)
        var ok = [OperationStep].plan(.start)
        ok.finishAll(at: t)
        #expect(ok.allSatisfy { $0.status == .done })
        var early = [OperationStep].plan(.create)
        early.fail(at: t)
        #expect(early.first?.status == .failed)
    }

    /// Colima makes the Docker context while Docker still provisions: "Set up docker commands" runs beside Docker, a later Docker or
    /// Kubernetes line never takes it back, done comes with Colima's done; a plan without the step never gains it (EV3-01).
    @Test func dockerCommandsRunsBesideDockerAndOnlyWhenPlanned() {
        var steps = [OperationStep].plan(.create, activate: true)
        steps.begin(.docker, at: t)
        steps.begin(.dockerCommands, at: t)
        #expect(steps.map(\.status) == [.done, .done, .running, .running])
        steps.begin(.docker, at: t)
        #expect(steps.map(\.status) == [.done, .done, .running, .running])
        steps.finishAll(at: t)
        #expect(steps.allSatisfy { $0.status == .done })
        var k8s = [OperationStep].plan(.create, kubernetes: true, activate: true)
        k8s.begin(.docker, at: t)
        k8s.begin(.dockerCommands, at: t)
        k8s.begin(.kubernetes, at: t)
        #expect(k8s.map(\.status) == [.done, .done, .done, .running, .running])
        var start = [OperationStep].plan(.start)
        start.begin(.dockerCommands, at: t)
        #expect(start.map(\.step) == [.vm, .docker] && start.allSatisfy { $0.status == .waiting })
    }
}
