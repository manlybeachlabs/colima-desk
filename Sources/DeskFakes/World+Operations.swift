import DeskKit
import Foundation

// Operations with progress (start, stop, create, delete, pull): every long call of the fake world registers one.
extension World {
    func beginOperation(_ kind: DeskOperation.Kind, machine: String, subject: String? = nil) -> UUID {
        let operation = DeskOperation(kind: kind, machine: machine, subject: subject, state: .running, started: Fake.epoch)
        operations.append(operation)
        if operations.count > 50 { operations.removeFirst(operations.count - 50) }
        publishOperations()
        return operation.id
    }

    func progress(_ id: UUID, _ line: String, fraction: Double? = nil) {
        guard let index = operations.firstIndex(where: { $0.id == id }) else { return }
        operations[index].progress.append(line)
        if let fraction { operations[index].fraction = fraction }
        publishOperations()
    }

    func finishOperation(_ id: UUID, error: DeskError? = nil) {
        guard let index = operations.firstIndex(where: { $0.id == id }) else { return }
        operations[index].state = error == nil ? .succeeded : (error?.code == .cancelled ? .cancelled : .failed)
        operations[index].error = error
        if error == nil { operations[index].fraction = 1 }
        publishOperations()
    }

    func isCancelled(_ id: UUID) -> Bool {
        operations.first(where: { $0.id == id })?.state == .cancelled
    }

    func publishOperations() {
        for continuation in operationListeners.values { continuation.yield(operations) }
    }

    func listenOperations(_ id: UUID, _ continuation: AsyncStream<[DeskOperation]>.Continuation) {
        operationListeners[id] = continuation
        continuation.yield(operations)
    }

    func stopListening(_ id: UUID) {
        operationListeners[id] = nil
    }

    func cancelOperation(_ id: UUID) throws {
        try check()
        guard let index = operations.firstIndex(where: { $0.id == id }) else { throw DeskError(.invalidInput, "No operation \(id.uuidString)") }
        guard !operations[index].state.isFinished else { return }
        operations[index].state = .cancelled
        operations[index].error = DeskError(.cancelled, "Cancelled")
        publishOperations()
    }
}

extension OperationsClient {
    public static func fake(_ world: World) -> Self {
        OperationsClient(
            updates: {
                AsyncStream { continuation in
                    let id = UUID()
                    Task { await world.listenOperations(id, continuation) }
                    continuation.onTermination = { _ in Task { await world.stopListening(id) } }
                }
            },
            current: { await world.operations },
            cancel: { try await world.cancelOperation($0) }
        )
    }
}
