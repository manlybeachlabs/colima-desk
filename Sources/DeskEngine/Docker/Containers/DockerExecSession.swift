// Copyright (c) 2026 Miro Hudak. MIT License. Adapted from colima-desktop's DockerExecSession.
import DeskKit
import Foundation

/// An interactive exec session over a hijacked Engine API connection.
/// With `Tty: true` the stream is raw (not multiplexed) in both directions.
final class DockerExecSession: TerminalSession {
    let output: AsyncThrowingStream<[UInt8], any Error>

    private let execID: String
    private let connection: any ByteStreamConnection
    private let engine: DockerEngine

    init(execID: String, hijacked: HijackedConnection, engine: DockerEngine) {
        self.execID = execID
        connection = hijacked.connection
        self.engine = engine
        let connection = hijacked.connection
        let initial = hijacked.initialBytes
        output = AsyncThrowingStream { continuation in
            let task = Task {
                if !initial.isEmpty { continuation.yield(initial) }
                do {
                    while let bytes = try await connection.receive() {
                        if !bytes.isEmpty { continuation.yield(bytes) }
                    }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: Task.isCancelled ? CancellationError() : error)
                }
            }
            continuation.onTermination = { _ in
                task.cancel()
                connection.close()
            }
        }
    }

    func write(_ bytes: [UInt8]) async throws {
        try await connection.send(bytes)
    }

    func resize(_ size: TerminalSize) async throws {
        _ = try await engine.send("POST", "/exec/\(DockerEngine.escape(execID))/resize?h=\(max(size.rows, 1))&w=\(max(size.columns, 1))", allowed: [200, 201])
    }

    func exitCode() async -> Int32? {
        guard let state = try? await engine.getJSON(DockerAPI.ExecInspect.self, "/exec/\(DockerEngine.escape(execID))/json"), state.running == false else { return nil }
        return state.exitCode.map(Int32.init)
    }

    func close() async {
        connection.close()
    }
}
