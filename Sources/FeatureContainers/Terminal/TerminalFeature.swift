import ComposableArchitecture
import DeskKit
import Foundation

/// The Terminal tab of a container: a shell (sh or bash) over `ExecClient.container`, typed input, copy and paste,
/// and a reconnect when the session ends (by itself when the container restarts).
@Reducer
public struct TerminalFeature: Sendable {
    public enum Shell: String, CaseIterable, Equatable, Sendable { case sh, bash
        var command: [String] { ["/bin/\(rawValue)"] }
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var machine: String
        public var containerID: String
        public var containerName: String
        public var shell: Shell = .sh
        public var status: Status = .idle
        public var transcript = TerminalTranscript()
        public var size = TerminalSize(columns: 100, rows: 28)
        public var copied = false
        public var sessionID = UUID()
        /// Waiting for the container to run again after a cut-off.
        public var autoReconnect = true

        public enum Status: Equatable, Sendable {
            case idle
            case connecting
            case connected
            case ended(exitCode: Int32?)
            case waitingForContainer
            case failed(DeskError)
        }

        public init(machine: String, containerID: String, containerName: String? = nil) {
            self.machine = machine
            self.containerID = containerID
            self.containerName = containerName ?? containerID
        }
    }

    public enum Action: Equatable, Sendable {
        case onAppear
        case onDisappear
        case opened
        case output([UInt8])
        case ended(Int32?)
        case failed(DeskError)
        case containerRunningAgain
        case shellChanged(Shell)
        case input(String)
        case paste(String)
        case interruptPressed
        case reconnectPressed
        case resized(TerminalSize)
        case copyPressed
        case copiedReset
    }

    enum CancelID { case session, wait, copied }

    @Dependency(\.execClient) var exec
    @Dependency(\.containersClient) var containers
    @Dependency(\.hostClient) var host
    @Dependency(\.terminalSessions) var sessions
    @Dependency(\.continuousClock) var clock
    @Dependency(\.uuid) var uuid

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                guard state.status == .idle else { return .none }
                return open(&state)

            case .onDisappear:
                let id = state.sessionID
                if state.status == .connected || state.status == .connecting { state.status = .idle }
                return .merge(.cancel(id: CancelID.session), .cancel(id: CancelID.wait), .run { _ in await sessions.remove(id)?.close() })

            case .opened:
                state.status = .connected
                return .none

            case let .output(bytes):
                state.transcript.feed(bytes)
                return .none

            case let .ended(code):
                state.status = .ended(exitCode: code)
                _ = sessions.remove(state.sessionID)
                // Cut off (not a clean exit): wait for the container to come back.
                guard state.autoReconnect, code != 0 else { return .none }
                state.status = .waitingForContainer
                let machine = state.machine, id = state.containerID
                return .run { send in
                    for _ in 0..<30 {
                        try await clock.sleep(for: .seconds(2))
                        if let details = try? await containers.inspect(machine, id), details.container.state.isRunning {
                            await send(.containerRunningAgain)
                            return
                        }
                    }
                    await send(.ended(0))
                }.cancellable(id: CancelID.wait, cancelInFlight: true)

            case let .failed(error):
                state.status = .failed(error)
                _ = sessions.remove(state.sessionID)
                return .none

            case .containerRunningAgain:
                state.transcript.feed(Array("\r\n[Container restarted - reconnecting]\r\n".utf8))
                return open(&state)

            case let .shellChanged(shell):
                guard shell != state.shell else { return .none }
                state.shell = shell
                let id = state.sessionID
                state.transcript = TerminalTranscript()
                return .merge(.cancel(id: CancelID.session), .cancel(id: CancelID.wait),
                              .run { _ in await sessions.remove(id)?.close() }, open(&state))

            case let .input(text), let .paste(text):
                guard state.status == .connected else { return .none }
                return write(Array(text.utf8), state.sessionID)

            case .interruptPressed:
                guard state.status == .connected else { return .none }
                return write([0x03], state.sessionID)

            case .reconnectPressed:
                state.transcript = TerminalTranscript()
                return .merge(.cancel(id: CancelID.wait), open(&state))

            case let .resized(size):
                guard size != state.size else { return .none }
                state.size = size
                let id = state.sessionID
                return .run { _ in try? await sessions.get(id)?.resize(size) }

            case .copyPressed:
                let text = state.transcript.text
                state.copied = true
                return .merge(.run { _ in await host.copy(text) },
                              .run { send in try await clock.sleep(for: .seconds(3)); await send(.copiedReset) }.cancellable(id: CancelID.copied, cancelInFlight: true))

            case .copiedReset:
                state.copied = false
                return .none
            }
        }
    }

    private func write(_ bytes: [UInt8], _ id: UUID) -> Effect<Action> {
        .run { send in
            do { try await sessions.get(id)?.write(bytes) } catch { await send(.ended(nil)) }
        }
    }

    private func open(_ state: inout State) -> Effect<Action> {
        state.status = .connecting
        state.sessionID = uuid()
        let machine = state.machine, container = state.containerID, command = state.shell.command, size = state.size, id = state.sessionID
        return .run { send in
            do {
                let session = try await exec.container(machine, container, command, size)
                sessions.set(id, session)
                await send(.opened)
                for try await chunk in session.output { await send(.output(chunk)) }
                await send(.ended(await session.exitCode()))
            } catch is CancellationError {
            } catch {
                await send(.failed(DeskError.wrap(error)))
            }
        }
        .cancellable(id: CancelID.session, cancelInFlight: true)
    }
}
