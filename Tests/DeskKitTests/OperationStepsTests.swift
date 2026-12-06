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
}
