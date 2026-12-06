import ComposableArchitecture
import Foundation

/// The engine of a new machine before create (D-039): the capability read once per run, the one-click choice ("Use Apple Virtualization
/// instead" / "Use Krunkit instead"), the (i) popover, and Install Krunkit (only when pressed) with its output. Used by the empty Machines
/// page, the New Machine sheet and first run's create step, so all three say the same.
@Reducer
public struct DefaultEngineFeature: Sendable {
    /// Install Krunkit: `brew install krunkit`'s lines, then done or the failure.
    public struct Install: Equatable, Sendable {
        public var lines: [String] = []
        public var running = true
        public var error: String?
        /// brew finished and the Mac is read again: the install still reads running until the read answers, so "Krunkit isn't installed."
        /// never comes back for the moment between (EV3-02).
        public var checking = false
        public init(lines: [String] = [], running: Bool = true, error: String? = nil) {
            self.lines = lines
            self.running = running
            self.error = error
        }
    }

    @ObservableState
    public struct State: Equatable, Sendable {
        /// nil until read.
        public var capability: EngineCapability?
        /// The one-click choice; nil: the capability's default.
        public var chosen: VMType?
        /// The (i) popover is open.
        public var infoShown = false
        public var install: Install?
        /// The command was copied (no Homebrew).
        public var copied = false

        public init(capability: EngineCapability? = nil, chosen: VMType? = nil) {
            self.capability = capability
            self.chosen = chosen
        }

        var known: EngineCapability { capability ?? .notChecked }

        /// The engine a create now uses. Krunkit missing on an otherwise eligible Mac: Krunkit stays the choice (create waits for
        /// Install Krunkit or "Use Apple Virtualization instead").
        public var vmType: VMType {
            if let chosen { return chosen }
            return known.canInstallKrunkit ? .krunkit : known.defaultVMType
        }

        /// Create waits: Krunkit is the choice but not installed.
        public var blocked: Bool { vmType == .krunkit && !known.isEligible }

        /// Why Create is off, said next to it (EV2-08); nil when it is on.
        public var blockedReason: String? { blocked ? EngineWords.blockedReason : nil }

        /// "2 CPUs · 4 GB memory limit · 100 GB disk limit · Lightweight engine (Krunkit) · about 300 MB to download".
        public func caption(hostMemoryBytes: UInt64) -> String {
            DefaultMachine.caption(hostMemoryBytes: hostMemoryBytes, engine: known, vmType: vmType)
        }

        /// The line under the caption; nil while not read.
        public var line: String? {
            guard capability != nil, known.missing != .notChecked else { return nil }
            if install?.checking == true { return "Checking Krunkit…" }
            if install?.running == true { return "Installing Krunkit…" }
            if vmType == .krunkit { return known.isEligible ? EngineWords.krunkitLine : "Krunkit isn't installed." }
            if let reason = known.reason, !known.canInstallKrunkit { return Self.fallbackLine(reason, missing: known.missing) }
            return EngineWords.vzLine
        }

        /// The (i) popover goes with the Krunkit line.
        public var showsInfo: Bool { capability != nil && vmType == .krunkit && known.isEligible }
        public var showsUseVZ: Bool { capability != nil && vmType == .krunkit && install?.running != true }
        public var showsUseKrunkit: Bool { vmType == .vz && chosen == .vz && (known.isEligible || known.canInstallKrunkit) }
        public var showsInstall: Bool { blocked && known.brewPath != nil && install?.running != true }
        /// No Homebrew: the command to copy.
        public var showsCopyCommand: Bool { blocked && known.brewPath == nil }
        /// Not eligible for a reason other than the program: Check Again reads the Mac again.
        public var showsCheckAgain: Bool { capability != nil && known.missing != nil && known.missing != .notChecked && !known.canInstallKrunkit }

        /// The recommended config on the engine of this create.
        public func config(name: String = DefaultMachine.name, hostMemoryBytes: UInt64, activate: Bool) -> MachineConfig {
            .recommended(name: name, hostMemoryBytes: hostMemoryBytes, activate: activate, vmType: vmType, engine: known)
        }

        /// "Krunkit needs macOS 14, so new machines use Apple Virtualization."
        static func fallbackLine(_ reason: String, missing: EngineCapability.Missing?) -> String {
            let need: String
            switch missing {
            case .appleSilicon?: need = "Krunkit needs an Apple silicon Mac"
            case .macOS?: need = "Krunkit needs macOS 14"
            case .colima?: need = "Krunkit needs Colima 0.10 or later"
            case .limaDriver?: need = "Lima has no Krunkit driver"
            default: need = reason
            }
            return "\(need), so new machines use Apple Virtualization."
        }
    }

    public enum Action: Equatable, Sendable {
        /// Reads the capability (`refresh`: again, not the run's cached answer).
        case load(refresh: Bool)
        case loaded(EngineCapability)
        case infoTapped
        case infoDismissed
        case useVZTapped
        case useKrunkitTapped
        case installTapped
        case installLine(String)
        case installFinished(String?)
        case copyCommandTapped
        case checkAgainTapped
    }

    @Dependency(\.engineClient) var engines
    @Dependency(\.hostClient) var host

    enum CancelID: Hashable { case install }

    public init() {}

    public var body: some ReducerOf<Self> {
        Reduce { state, action in
            switch action {
            case let .load(refresh):
                return .run { send in await send(.loaded(await engines.capability(refresh))) }
            case let .loaded(capability):
                state.capability = capability
                // The read after Install Krunkit answered: the install ends now, straight into the ready line (EV3-02).
                if state.install?.checking == true {
                    state.install?.checking = false
                    state.install?.running = false
                }
                @Shared(.engineCapability) var shared
                $shared.withLock { $0 = capability }
                // Installed: the Krunkit choice holds; a choice the Mac cannot give goes.
                if state.chosen == .krunkit, !capability.isEligible, !capability.canInstallKrunkit { state.chosen = nil }
                return .none
            case .infoTapped:
                state.infoShown.toggle()
                return .none
            case .infoDismissed:
                state.infoShown = false
                return .none
            case .useVZTapped:
                state.chosen = .vz
                Self.share(.vz)
                state.infoShown = false
                state.install = state.install?.running == true ? state.install : nil
                return .none
            case .useKrunkitTapped:
                state.chosen = .krunkit
                Self.share(.krunkit)
                return .none
            case .installTapped:
                guard state.showsInstall else { return .none }
                state.install = Install()
                state.chosen = .krunkit
                return .run { send in
                    do {
                        for try await line in engines.installKrunkit() { await send(.installLine(line)) }
                        await send(.installFinished(nil))
                    } catch {
                        let words = (error as? DeskError).map { e in e.recovery.map { "\(e.message). \($0)." } ?? e.message } ?? error.localizedDescription
                        await send(.installFinished(words))
                    }
                }
                .cancellable(id: CancelID.install, cancelInFlight: true)
            case let .installLine(line):
                state.install?.lines.append(line)
                return .none
            case let .installFinished(error):
                state.install?.error = error
                // Done: keep the install running until the read below answers (no flash of the old "isn't installed" line, EV3-02).
                if error == nil { state.install?.checking = true } else { state.install?.running = false }
                // Read the Mac again: the new krunkit makes it eligible (or says what is still missing).
                return .send(.load(refresh: true))
            case .copyCommandTapped:
                state.copied = true
                return .run { _ in await host.copy(EngineCapability.installCommand) }
            case .checkAgainTapped:
                return .send(.load(refresh: true))
            }
        }
    }
}

extension DefaultEngineFeature {
    /// The one-click choice made on any page, for the one-click creates that have no engine store of their own (`DefaultMachine.create`).
    static func share(_ choice: VMType?) {
        @Shared(.engineChoice) var shared
        $shared.withLock { $0 = choice }
    }
}

extension SharedKey where Self == InMemoryKey<VMType?>.Default {
    /// The engine last chosen with "Use Apple Virtualization instead" / "Use Krunkit instead" (nil: the Mac's default), this run only.
    public static var engineChoice: Self {
        Self[.inMemory("engineChoice"), default: nil]
    }
}

extension SharedKey where Self == InMemoryKey<EngineCapability?>.Default {
    /// This Mac's engine capability as last read (the shell reads it at launch, the engine choice when it reads again); nil until read.
    /// The engine-off pages name the default machine's engine from it, the same words as the empty Machines page.
    public static var engineCapability: Self {
        Self[.inMemory("engineCapability"), default: nil]
    }
}

extension DefaultMachine {
    /// The line under Create Default Machine for a capability read elsewhere (`engineCapability`), with the engine a one-click create uses:
    /// the same words as the empty Machines page.
    public static func caption(hostMemoryBytes: UInt64, capability: EngineCapability?) -> String {
        DefaultEngineFeature.State(capability: capability).caption(hostMemoryBytes: hostMemoryBytes)
    }
}
