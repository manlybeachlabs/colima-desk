import ComposableArchitecture
import DeskKit
import Foundation

/// The in-flight terminal session of the detail page. The session is not `Equatable`, so state keeps only its phase; this slot keeps the object.
public final class MachineTerminalSlot: Sendable {
    let session = LockIsolated<(any TerminalSession)?>(nil)
    public init() {}
}

private enum MachineTerminalSlotKey: DependencyKey {
    static let liveValue = MachineTerminalSlot()
    static let testValue = MachineTerminalSlot()
}

extension DependencyValues {
    var machineTerminalSlot: MachineTerminalSlot {
        get { self[MachineTerminalSlotKey.self] }
        set { self[MachineTerminalSlotKey.self] = newValue }
    }
}

/// Info and Terminal of one machine (child of the Machines page).
@Reducer
public struct MachineDetailFeature: Sendable {
    public enum Tab: Int, Equatable, Sendable, CaseIterable {
        case info, terminal
        public var title: String { self == .info ? "Info" : "Terminal" }
    }

    public enum TerminalPhase: Equatable, Sendable {
        case idle
        case connecting
        case connected
        case ended(exitCode: Int32?)
        case failed(DeskError)
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        public var machine: Machine
        public var tab: Tab = .info
        public var config: MachineConfig?
        public var usage: VMUsage?
        public var engine: EngineInfo?
        public var infoError: DeskError?
        public var phase: TerminalPhase = .idle
        public var transcript = ""
        public var input = ""

        public init(machine: Machine, tab: Tab = .info) {
            self.machine = machine
            self.tab = tab
        }
    }

    public enum Action: Equatable, Sendable, BindableAction {
        case binding(BindingAction<State>)
        case onAppear
        case selectTab(Tab)
        case machineUpdated(Machine)
        case infoLoaded(config: MachineConfig?, usage: VMUsage?, engine: EngineInfo?, error: DeskError?)
        case connect
        case terminalOutput([UInt8])
        case terminalEnded(exitCode: Int32?, error: DeskError?)
        case sendInput
        case interrupt
        case disconnect
        case clearTranscript
    }

    enum CancelID { case terminal, info }
    static let transcriptLimit = 20_000

    @Dependency(\.machinesClient) var machines
    @Dependency(\.execClient) var exec
    @Dependency(\.machineTerminalSlot) var slot

    public init() {}

    public var body: some ReducerOf<Self> {
        BindingReducer()
        Reduce { state, action in
            switch action {
            case .binding:
                return .none
            case .onAppear:
                return loadInfo(state)
            case let .selectTab(tab):
                state.tab = tab
                // The Terminal tab draws DeskTerminal's pane, which opens its own session (view-owned `TerminalModel`).
                return .none
            case let .machineUpdated(machine):
                let changed = state.machine.status != machine.status
                state.machine = machine
                if changed {
                    if machine.status != .running, state.phase == .connected || state.phase == .connecting {
                        state.phase = .ended(exitCode: nil)
                        return .merge(.cancel(id: CancelID.terminal), .run { [slot] _ in await slot.session.value?.close() }, loadInfo(state))
                    }
                    return loadInfo(state)
                }
                return .none
            case let .infoLoaded(config, usage, engine, error):
                state.config = config
                state.usage = usage
                state.engine = engine
                state.infoError = error
                return .none
            case .connect:
                guard state.machine.status == .running else {
                    state.phase = .failed(.machineNotRunning(state.machine.name))
                    return .none
                }
                state.phase = .connecting
                state.transcript = ""
                let name = state.machine.name
                return .run { [exec, slot] send in
                    do {
                        let session = try await exec.machine(name, TerminalSize())
                        slot.session.setValue(session)
                        for try await chunk in session.output { await send(.terminalOutput(chunk)) }
                        await send(.terminalEnded(exitCode: await session.exitCode(), error: nil))
                    } catch {
                        await send(.terminalEnded(exitCode: nil, error: DeskError.wrap(error)))
                    }
                    slot.session.setValue(nil)
                }
                .cancellable(id: CancelID.terminal, cancelInFlight: true)
            case let .terminalOutput(bytes):
                state.phase = .connected
                state.transcript += TerminalText.clean(bytes)
                if state.transcript.count > Self.transcriptLimit { state.transcript = String(state.transcript.suffix(Self.transcriptLimit)) }
                return .none
            case let .terminalEnded(code, error):
                state.phase = error.map { .failed($0) } ?? .ended(exitCode: code)
                return .none
            case .sendInput:
                guard state.phase == .connected else { return .none }
                let line = state.input
                state.input = ""
                return .run { [slot] _ in try? await slot.session.value?.write(Array((line + "\n").utf8)) }
            case .interrupt:
                return .run { [slot] _ in try? await slot.session.value?.write([3]) }
            case .disconnect:
                state.phase = .idle
                return .merge(.cancel(id: CancelID.terminal), .run { [slot] _ in await slot.session.value?.close(); slot.session.setValue(nil) })
            case .clearTranscript:
                state.transcript = ""
                return .none
            }
        }
    }

    private func loadInfo(_ state: State) -> Effect<Action> {
        let name = state.machine.name
        let running = state.machine.status == .running
        return .run { [machines] send in
            do {
                let config = try await machines.config(name)
                var usage: VMUsage?
                var engine: EngineInfo?
                if running {
                    usage = try? await machines.usage(name)
                    engine = try? await machines.engineInfo(name)
                }
                await send(.infoLoaded(config: config, usage: usage, engine: engine, error: nil))
            } catch {
                await send(.infoLoaded(config: nil, usage: nil, engine: nil, error: DeskError.wrap(error)))
            }
        }
        .cancellable(id: CancelID.info, cancelInFlight: true)
    }
}

/// Turns raw terminal bytes into plain text lines for the transcript (ANSI escape sequences removed, CR LF to LF).
public enum TerminalText {
    public static func clean(_ bytes: [UInt8]) -> String {
        var text = String(decoding: bytes, as: UTF8.self)
        text = text.replacingOccurrences(of: "\u{1B}\\[[0-9;?]*[ -/]*[@-~]", with: "", options: .regularExpression)
        text = text.replacingOccurrences(of: "\u{1B}\\][^\u{07}]*\u{07}", with: "", options: .regularExpression)
        return text.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n")
    }
}
