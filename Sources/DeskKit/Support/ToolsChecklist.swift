import ComposableArchitecture
import Foundation

/// One Install with Homebrew run (D-040, T14): Colima, the docker command and Krunkit (eligible Macs) in one list; it installs exactly the
/// missing ones, one formula per brew call, only when pressed. First run's tools step and the not-installed pages (Machines, Commands) keep it.
public struct ToolInstall: Equatable, Sendable {
    public enum Status: String, Equatable, Sendable { case waiting, installing, installed, failed }

    /// The tools this press installs, in order.
    public var queue: [DeskTool]
    public var status: [DeskTool: Status] = [:]
    /// Homebrew's last line per tool (under its row).
    public var lastLine: [DeskTool: String] = [:]
    /// What failed, in plain words, per tool.
    public var errors: [DeskTool: String] = [:]
    /// Every Homebrew line of this run (Show Output).
    public var log: [String] = []
    public var running = true

    public init(queue: [DeskTool]) {
        self.queue = queue
        for tool in queue { status[tool] = .waiting }
    }
}

/// How a tool's row reads.
public enum ToolRowState: Equatable, Sendable {
    /// nil: installed by this run, not read again yet.
    case installed(ToolReport.Found?)
    case missing
    /// Krunkit skipped for Apple Virtualization.
    case skipped
    case waiting
    case installing(String?)
    case failed(String)

    /// The row of `tool` from what was read, this run's install and the Krunkit choice (first run and the not-installed pages read it the same).
    public static func of(_ tool: DeskTool, report: ToolReport, install: ToolInstall?, krunkitSkipped: Bool) -> ToolRowState {
        if let install, let status = install.status[tool] {
            switch status {
            case .waiting: if install.running { return .waiting }
            case .installing: return .installing(install.lastLine[tool])
            case .failed: if !report.isInstalled(tool) { return .failed(install.errors[tool] ?? "Homebrew failed") }
            case .installed: return .installed(report.found[tool])
            }
        }
        if let found = report.found[tool] { return .installed(found) }
        if tool == .krunkit, krunkitSkipped { return .skipped }
        return .missing
    }

    /// The row's state in one word (its accessibility value).
    public var word: String {
        switch self {
        case .installed: "installed"
        case .missing: "missing"
        case .skipped: "skipped"
        case .waiting: "waiting"
        case .installing: "installing"
        case .failed: "failed"
        }
    }
}

/// "What Colima Desk needs" on a page whose tool went away after first run (D-040, r2-onboard's recommendation): the Machines page when
/// Colima is gone, the Commands page when Colima or the docker command is gone. The same list, words and Install with Homebrew as first run's
/// tools step; when everything needed is back it tells the page (`delegate(.ready)`), which reads again (the empty Machines page with Create
/// Default Machine).
@Reducer
public struct ToolsChecklistFeature: Sendable {
    @ObservableState
    public struct State: Equatable, Sendable {
        /// What this Mac has; nil until read.
        public var tools: ToolReport?
        public var install: ToolInstall?
        public var showsOutput = false
        /// The command last copied (its Copy button says Copied).
        public var copiedCommand: String?
        public var isChecking = false
        /// Krunkit dropped for Apple Virtualization (this page only; new machines still ask in the sheet).
        public var krunkitSkipped = false
        /// A read found Colima or docker missing (so finding them later is news for the page, never a loop with a page that disagrees).
        public var sawMissing = false

        public init(tools: ToolReport? = nil) { self.tools = tools }

        /// Read (or, before the first read, Colima missing with docker and Homebrew there: the page knows only that Colima is gone).
        public var report: ToolReport {
            tools ?? ToolReport(found: [.docker: ToolReport.Found(path: "docker")], krunkitEligible: false, brewPath: "/opt/homebrew/bin/brew")
        }

        public var toolsToInstall: [DeskTool] { report.missing.filter { $0 != .krunkit || !krunkitSkipped } }
        public var isInstalling: Bool { install?.running == true }
        public var canInstall: Bool { !toolsToInstall.isEmpty && report.brewPath != nil && !isInstalling }
        public var failed: Bool { !(install?.errors.isEmpty ?? true) }
        /// Colima and the docker command are there (Krunkit is optional): the page can work.
        public var hasRequired: Bool { report.isInstalled(.colima) && report.isInstalled(.docker) }

        /// A read found Colima or the docker command missing (the page shows the list even when its own read still works).
        public var readsMissing: Bool { tools != nil && !hasRequired }

        public func row(_ tool: DeskTool) -> ToolRowState {
            ToolRowState.of(tool, report: report, install: install, krunkitSkipped: krunkitSkipped)
        }
    }

    public enum Action: Equatable, Sendable {
        /// The list shows: read the tools.
        case onAppear
        case checkAgain
        case toolsRead(ToolReport)
        case installTapped
        case toolStarted(DeskTool)
        case toolLine(DeskTool, String)
        case toolFinished(DeskTool, String?)
        case installEnded
        case cancelTapped
        case outputToggled
        case copyCommandTapped(String)
        case useVZTapped
        case useKrunkitTapped
        case delegate(Delegate)

        public enum Delegate: Equatable, Sendable {
            /// Colima and docker are installed: the page reads again.
            case ready
        }
    }

    private enum CancelID { case install }

    @Dependency(\.engineClient) var engines
    @Dependency(\.hostClient) var hostClient

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case .onAppear:
                return read()
            case .checkAgain:
                state.isChecking = true
                return read()
            case let .toolsRead(report):
                let asked = state.isChecking
                state.tools = report
                state.isChecking = false
                let wasMissing = state.sawMissing
                if !state.hasRequired { state.sawMissing = true }
                // Back (installed here or in Terminal) and nothing runs: the page reads again (after Check Again, always).
                return state.hasRequired && !state.isInstalling && (wasMissing || asked) ? .send(.delegate(.ready)) : .none
            case .installTapped:
                guard state.canInstall else { return .none }
                let queue = state.toolsToInstall
                var install = ToolInstall(queue: queue)
                install.log = state.install?.log ?? []
                state.install = install
                return .run { send in
                    // One formula per brew call, so the failed tool is known; a failure does not stop the others.
                    for tool in queue {
                        await send(.toolStarted(tool))
                        do {
                            for try await line in engines.installTool(tool) { await send(.toolLine(tool, line)) }
                            try Task.checkCancellation()
                            await send(.toolFinished(tool, nil))
                        } catch is CancellationError {
                            return
                        } catch {
                            await send(.toolFinished(tool, (error as? DeskError)?.message ?? error.localizedDescription))
                        }
                    }
                    await send(.installEnded)
                }
                .cancellable(id: CancelID.install, cancelInFlight: true)
            case let .toolStarted(tool):
                state.install?.status[tool] = .installing
                state.install?.log.append("$ brew install \(tool.formula)")
                return .none
            case let .toolLine(tool, line):
                state.install?.lastLine[tool] = line
                state.install?.log.append(line)
                return .none
            case let .toolFinished(tool, error):
                state.install?.status[tool] = error == nil ? .installed : .failed
                state.install?.errors[tool] = error
                return .none
            case .installEnded:
                state.install?.running = false
                return read()
            case .cancelTapped:
                guard var install = state.install, install.running else { return .none }
                install.running = false
                for (tool, status) in install.status where status == .installing || status == .waiting { install.status[tool] = nil }
                install.log.append("Cancelled.")
                state.install = install
                return .merge(.cancel(id: CancelID.install), read())
            case .outputToggled:
                state.showsOutput.toggle()
                return .none
            case let .copyCommandTapped(command):
                state.copiedCommand = command
                return .run { _ in await hostClient.copy(command) }
            case .useVZTapped:
                guard !state.isInstalling else { return .none }
                state.krunkitSkipped = true
                return .none
            case .useKrunkitTapped:
                guard !state.isInstalling else { return .none }
                state.krunkitSkipped = false
                return .none
            case .delegate:
                return .none
            }
        }
    }

    private func read() -> Effect<Action> {
        .run { send in await send(.toolsRead(await engines.tools())) }
    }
}
