// Copyright (c) 2026 Miro Hudak. MIT License. Request shapes adapted from colima-desktop's DockerEngineClient.
import DeskKit
import Foundation

/// The container part of the Docker port: list, inspect, actions, Compose project actions, logs, events and exec.
/// The backend composes the whole `DockerPort` from the per-area structs.
public struct DockerContainers: Sendable {
    public let engine: DockerEngine

    public init(engine: DockerEngine) {
        self.engine = engine
    }

    /// The limit for actions that wait for a container to stop.
    static let slowActionTimeout: Duration = .seconds(180)

    // MARK: Queries

    /// Every container, stopped ones too.
    public func containers() async throws -> [Container] {
        try await engine.getJSON([DockerAPI.ContainerSummary].self, "/containers/json?all=1").map(\.domain)
    }

    public func inspect(_ id: String) async throws -> ContainerDetails {
        try await engine.getJSON(DockerAPI.ContainerInspect.self, "/containers/\(DockerEngine.escape(id))/json").domain
    }

    // MARK: Actions

    public func perform(_ action: ContainerAction, on id: String) async throws {
        // 304: already in that state.
        // Stop and restart wait for the container's own stop timeout (10 s by default, more when it is set higher).
        let slow = action == .stop || action == .restart
        _ = try await engine.send("POST", "/containers/\(DockerEngine.escape(id))/\(action.rawValue)", allowed: [200, 204, 304], timeout: slow ? Self.slowActionTimeout : nil)
    }

    /// Without `force` the engine refuses (409) to remove a running container.
    public func remove(_ id: String, force: Bool) async throws {
        _ = try await engine.send("DELETE", "/containers/\(DockerEngine.escape(id))?force=\(force ? 1 : 0)", allowed: [200, 204], timeout: Self.slowActionTimeout)
    }

    // MARK: Compose projects

    /// Runs an action on every container of a Compose project. Stop-like actions run in reverse list order so dependents go first.
    /// Containers that already are in the target state are skipped. Returns the number of containers touched.
    @discardableResult
    public func perform(_ action: ContainerAction, project: String) async throws -> Int {
        let members = try await containers().filter { $0.composeProject == project }
        guard !members.isEmpty else { throw DeskError(.containerNotFound, "No Compose project named \(project)") }
        let wanted: [Container]
        switch action {
        case .start: wanted = members.filter { !$0.state.isRunning }
        case .stop, .kill, .pause: wanted = members.filter { $0.state.isRunning }.reversed()
        case .unpause: wanted = members.filter { $0.state == .paused }
        case .restart: wanted = members
        }
        for container in wanted { try await perform(action, on: container.id) }
        return wanted.count
    }

    /// Removes every container of a Compose project.
    @discardableResult
    public func remove(project: String, force: Bool) async throws -> Int {
        let members = try await containers().filter { $0.composeProject == project }
        guard !members.isEmpty else { throw DeskError(.containerNotFound, "No Compose project named \(project)") }
        for container in members.reversed() { try await remove(container.id, force: force) }
        return members.count
    }

    // MARK: Streams

    public func logs(_ id: String, options: LogOptions) -> AsyncThrowingStream<LogLine, any Error> {
        var query = "follow=\(options.follow ? 1 : 0)&stdout=1&stderr=1&timestamps=\(options.timestamps ? 1 : 0)"
        query += "&tail=\(options.tail.map(String.init) ?? "all")"
        if let since = options.since { query += "&since=" + String(format: "%.9f", since.timeIntervalSince1970) }
        let suffix = "/containers/\(DockerEngine.escape(id))/logs?\(query)"
        let engine = engine
        let timestamps = options.timestamps
        return AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let response = try await engine.stream("GET", suffix)
                    let multiplexed = try await Self.isMultiplexed(response.head, engine: engine, id: id)
                    var demuxer = MultiplexedStreamDemuxer()
                    var assembler = LogLineAssembler(parsesTimestamps: timestamps)
                    for try await bytes in response.body {
                        if multiplexed {
                            for frame in try demuxer.feed(bytes) {
                                for line in assembler.feed(frame.payload, stream: frame.stream) { continuation.yield(line) }
                            }
                        } else {
                            for line in assembler.feed(bytes, stream: .stdout) { continuation.yield(line) }
                        }
                    }
                    for line in assembler.flush() { continuation.yield(line) }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: DeskError.wrap(error))
                }
            }
            // Cancelling the consumer closes the connection (the stream's own termination handler).
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    /// The engine's events (every type) until cancelled.
    public func events() -> AsyncThrowingStream<ContainerEvent, any Error> {
        let engine = engine
        return AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let response = try await engine.stream("GET", "/events")
                    var buffer: [UInt8] = []
                    let decoder = DockerJSON.decoder
                    for try await bytes in response.body {
                        buffer += bytes
                        while let newline = buffer.firstIndex(of: 10) {
                            let line = Array(buffer[..<newline])
                            buffer.removeSubrange(...newline)
                            guard let event = try? decoder.decode(DockerAPI.Event.self, from: Data(line)) else { continue }
                            let time = event.timeNano.map { Date(timeIntervalSince1970: Double($0) / 1e9) }
                                ?? event.time.map { Date(timeIntervalSince1970: Double($0)) } ?? Date()
                            continuation.yield(ContainerEvent(type: event.type ?? "", action: event.action ?? "", id: event.actor?.iD ?? "", time: time))
                        }
                    }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: DeskError.wrap(error))
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    // MARK: Exec

    /// Starts `command` with a TTY in the container and hands back the hijacked connection as a terminal session.
    public func exec(_ id: String, command: [String], size: TerminalSize) async throws -> any TerminalSession {
        struct CreateBody: Encodable {
            let AttachStdin = true
            let AttachStdout = true
            let AttachStderr = true
            let Tty = true
            let Cmd: [String]
            let Env = ["TERM=xterm-256color", "COLORTERM=truecolor"]
            let ConsoleSize: [Int]
        }
        struct StartBody: Encodable {
            let Detach = false
            let Tty = true
            let ConsoleSize: [Int]
        }
        let consoleSize = [max(size.rows, 1), max(size.columns, 1)]
        let create = try await engine.postJSON("/containers/\(DockerEngine.escape(id))/exec", body: CreateBody(Cmd: command, ConsoleSize: consoleSize), allowed: [201])
        let execID = try DockerJSON.decode(DockerAPI.ExecCreated.self, from: create.body, endpoint: "exec create").id
        let startBody = try JSONEncoder().encode(StartBody(ConsoleSize: consoleSize))
        let hijacked = try await engine.http.upgrade(HTTPRequest(
            method: "POST",
            target: try await engine.path("/exec/\(DockerEngine.escape(execID))/start"),
            headers: ["Content-Type": "application/json"],
            body: Array(startBody)
        ))
        return DockerExecSession(execID: execID, hijacked: hijacked, engine: engine)
    }

    // MARK: Helpers

    private static func isMultiplexed(_ head: HTTPResponseHead, engine: DockerEngine, id: String) async throws -> Bool {
        let contentType = head.headers["Content-Type"] ?? ""
        if contentType.contains("multiplexed-stream") { return true }
        if contentType.contains("raw-stream") { return false }
        // Engines before API 1.42 send no stream content type; a TTY container's logs are raw.
        let config = try await engine.getJSON(DockerAPI.ContainerInspect.self, "/containers/\(DockerEngine.escape(id))/json").config
        return !(config?.tty ?? false)
    }
}
