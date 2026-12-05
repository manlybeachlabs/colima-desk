import DeskKit
import Foundation

// The backend's words for the errors of the one error model (DeskError). Every client call goes through `deskErrors`, so a caller
// only ever sees a DeskError with a recovery hint where one helps.

extension DeskError {
    public static let cancelled = DeskError(.cancelled, "Cancelled")

    public static func dockerUnreachable(_ machine: String) -> DeskError {
        DeskError(.dockerUnreachable, "Cannot reach the Docker engine of \(machine)", recovery: "Restart the machine")
    }

    public static func notDocker(_ machine: String, runtime: ContainerRuntime) -> DeskError {
        DeskError(.dockerUnreachable, "Machine \(machine) runs \(runtime.rawValue), not Docker", recovery: "Create a machine with the Docker runtime")
    }

    public static func kubernetesOff(_ machine: String) -> DeskError {
        DeskError(.kubernetesOff, "Kubernetes is off on \(machine)", recovery: "Turn Kubernetes on: cdesk machines edit \(machine) --kubernetes")
    }

    public static let kubectlMissing = DeskError(.kubectlMissing, "kubectl is not installed", recovery: "Install it with Homebrew: brew install kubectl")

    public static func operationNotFound(_ id: UUID) -> DeskError {
        DeskError(.invalidInput, "No operation \(id.uuidString.prefix(8).lowercased())")
    }

    /// Like `wrap`, and also reads a cancelled URL or POSIX call as a cancellation.
    public static func backend(_ error: any Error) -> DeskError {
        if let desk = error as? DeskError { return desk }
        if error is CancellationError { return .cancelled }
        let ns = error as NSError
        if ns.domain == NSURLErrorDomain && ns.code == NSURLErrorCancelled { return .cancelled }
        return .wrap(error)
    }
}

/// Runs `body` and turns any error into a DeskError.
func deskErrors<T: Sendable>(_ body: () async throws -> T) async throws(DeskError) -> T {
    do { return try await body() } catch { throw DeskError.backend(error) }
}

/// A stream that runs `body` in a task, relays what it yields, ends with a DeskError on failure, and cancels the task when the
/// consumer stops listening.
func relay<Element: Sendable>(_ body: @escaping @Sendable (AsyncThrowingStream<Element, any Error>.Continuation) async throws -> Void)
    -> AsyncThrowingStream<Element, any Error> {
    AsyncThrowingStream { continuation in
        let task = Task {
            do {
                try await body(continuation)
                continuation.finish()
            } catch {
                continuation.finish(throwing: DeskError.backend(error))
            }
        }
        continuation.onTermination = { _ in task.cancel() }
    }
}

/// Relays every element of a port's stream (resolved asynchronously) with DeskError mapping.
func relay<Element: Sendable>(_ make: @escaping @Sendable () async throws -> AsyncThrowingStream<Element, any Error>)
    -> AsyncThrowingStream<Element, any Error> {
    relay { continuation in
        for try await element in try await make() { continuation.yield(element) }
    }
}

extension Result where Failure == any Error {
    /// The outcome of an async throwing call.
    init(_ body: () async throws -> Success) async {
        do { self = .success(try await body()) } catch { self = .failure(error) }
    }
}
