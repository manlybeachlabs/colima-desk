import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureFirstRun

/// First run's "What Colima Desk needs" (D-040, T14): the tools in one list, Install with Homebrew only when pressed, exactly the missing
/// formulas one per call, then first run goes on to the machine step.
@MainActor
@Suite struct FirstRunToolsTests {
    private func store(_ scenario: Scenario, capability: EngineCapability = .krunkitMissing, brew: Bool = true, failing: DeskTool? = nil,
                       installs: LockIsolated<[DeskTool]>, copied: LockIsolated<[String]> = .init([]),
                       _ extra: (inout DependencyValues) -> Void = { _ in }) async -> (TestStoreOf<FirstRunFeature>, World) {
        let world = World(scenario: scenario, delay: .zero)
        await world.setEngineCapability(capability)
        await world.setTools(brew: brew, failing: failing)
        let store = TestStore(initialState: FirstRunFeature.State()) { FirstRunFeature() } withDependencies: {
            world.clients.install(into: &$0)
            $0.continuousClock = ImmediateClock()
            $0.hostClient.memoryBytes = { 16 << 30 }
            $0.hostClient.copy = { text in copied.withValue { $0.append(text) } }
            $0.date.now = Date(timeIntervalSince1970: 0)
            let install = $0.engineClient.installTool
            $0.engineClient.installTool = { tool in installs.withValue { $0.append(tool) }; return install(tool) }
            extra(&$0)
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        return (store, world)
    }

    private func runInstall(_ store: TestStoreOf<FirstRunFeature>) async {
        await store.send(.toolsInstallTapped)
        await store.receive(\.toolsInstallEnded, timeout: .seconds(5))
        await store.receive(\.loaded, timeout: .seconds(5))
        await store.skipReceivedActions(strict: false)
    }

    /// No Colima, no docker, no Krunkit on an eligible Mac: three rows missing, nothing installs before the press; Install with Homebrew
    /// installs the three, one formula per call, then first run goes straight on to Create Default Machine.
    @Test func CASE_SET_40_toolsAllMissingInstallAll() async {
        let installs = LockIsolated<[DeskTool]>([])
        let (store, _) = await store(.noColima, installs: installs)
        #expect(store.state.showsTools)
        #expect(store.state.toolReport.tools == [.colima, .docker, .krunkit])
        #expect(DeskTool.allCases.map { store.state.toolRow($0) } == [.missing, .missing, .missing])
        #expect(store.state.canInstallTools && installs.value.isEmpty)
        await runInstall(store)
        #expect(installs.value == [.colima, .docker, .krunkit])
        #expect(store.state.toolInstall?.status == [.colima: .installed, .docker: .installed, .krunkit: .installed])
        #expect(store.state.toolInstall?.log.contains("$ brew install docker") == true)
        #expect(!store.state.showsTools)
        #expect(store.state.currentStep == .machine)
        #expect(store.state.engine.capability?.isEligible == true)
    }

    /// Colima and docker installed, Krunkit missing on an eligible Mac (the common case): the list shows Krunkit as optional, Install runs
    /// only `brew install krunkit`; the installed tools are never passed to brew.
    @Test func CASE_SET_41_toolsOnlyKrunkitMissing() async {
        let installs = LockIsolated<[DeskTool]>([])
        let (store, _) = await store(.empty, installs: installs)
        #expect(store.state.showsTools && store.state.toolsToInstall == [.krunkit])
        if case .installed = store.state.toolRow(.colima) {} else { Issue.record("colima should read installed") }
        await runInstall(store)
        #expect(installs.value == [.krunkit])
        #expect(!store.state.showsTools && store.state.currentStep == .machine)
    }

    /// No Homebrew: no Install (a press does nothing), the commands to copy (Homebrew's own and `brew install` of the missing tools), Check Again.
    @Test func CASE_SET_42_toolsNoHomebrew() async {
        let installs = LockIsolated<[DeskTool]>([])
        let copied = LockIsolated<[String]>([])
        let (store, _) = await store(.noColima, brew: false, installs: installs, copied: copied)
        #expect(store.state.showsTools && !store.state.canInstallTools)
        await store.send(.toolsInstallTapped)
        #expect(store.state.toolInstall == nil && installs.value.isEmpty)
        #expect(ToolWords.brewInstallCommand(store.state.toolsToInstall) == "brew install colima docker krunkit")
        await store.send(.copyCommandTapped(ToolWords.homebrewInstallCommand)) { $0.copiedCommand = ToolWords.homebrewInstallCommand }
        await store.skipInFlightEffects(strict: false)
        #expect(copied.value == [ToolWords.homebrewInstallCommand])
        #expect(ToolWords.homebrewInstallCommand.contains("Homebrew/install/HEAD/install.sh"))
        await store.send(.checkAgain)
        await store.receive(\.loaded)
        #expect(store.state.showsTools)
    }

    /// One formula fails: its row says which and why, the others are installed; Try Again retries only what is still missing.
    @Test func CASE_SET_43_toolsOneFailsThenTryAgain() async {
        let installs = LockIsolated<[DeskTool]>([])
        let (store, world) = await store(.noColima, failing: .docker, installs: installs)
        await runInstall(store)
        #expect(installs.value == [.colima, .docker, .krunkit])
        #expect(store.state.showsTools && store.state.toolsFailed)
        #expect(store.state.toolsToInstall == [.docker])
        guard case let .failed(words) = store.state.toolRow(.docker) else { Issue.record("docker should read failed"); return }
        #expect(words.contains("brew install docker failed"))
        if case .installed = store.state.toolRow(.colima) {} else { Issue.record("colima should stay installed") }
        if case .installed = store.state.toolRow(.krunkit) {} else { Issue.record("krunkit should stay installed") }
        await world.setTools(failing: nil)
        installs.setValue([])
        await runInstall(store)
        #expect(installs.value == [.docker])
        #expect(!store.state.showsTools && store.state.currentStep == .machine)
    }

    /// "Use Apple Virtualization instead" drops Krunkit from the install and makes Apple Virtualization the engine of the default machine.
    @Test func CASE_SET_44_toolsKrunkitSkipped() async {
        let installs = LockIsolated<[DeskTool]>([])
        let (store, _) = await store(.noColima, installs: installs)
        await store.send(.toolsUseVZTapped)
        await store.receive(\.engine.useVZTapped)
        #expect(store.state.toolRow(.krunkit) == .skipped)
        #expect(store.state.toolsToInstall == [.colima, .docker])
        await runInstall(store)
        #expect(installs.value == [.colima, .docker])
        #expect(!store.state.showsTools && store.state.engine.vmType == .vz)
        // Back to Krunkit from the engine line: the tools step shows again with Krunkit to install (one install surface).
        await store.send(.engine(.useKrunkitTapped))
        #expect(store.state.showsTools && store.state.toolsToInstall == [.krunkit])
    }

    /// A Mac that cannot use Krunkit (Intel, macOS 13): no Krunkit row, only Colima and the docker command.
    @Test func CASE_SET_45_toolsNotEligibleNoKrunkitRow() async {
        let installs = LockIsolated<[DeskTool]>([])
        let (store, _) = await store(.noColima, capability: EngineCapability(missing: .appleSilicon), installs: installs)
        #expect(store.state.toolReport.tools == [.colima, .docker])
        await runInstall(store)
        #expect(installs.value == [.colima, .docker])
        #expect(!store.state.showsTools)
    }

    /// Cancel ends the running brew (its stream is terminated) and the tool reads missing again.
    @Test func CASE_SET_46_toolsCancel() async {
        let installs = LockIsolated<[DeskTool]>([])
        let ended = LockIsolated(false)
        let (store, _) = await store(.noColima, installs: installs) {
            $0.engineClient.installTool = { _ in
                AsyncThrowingStream { continuation in
                    continuation.yield("==> Fetching downloads for: colima")
                    continuation.onTermination = { _ in ended.setValue(true) }
                }
            }
        }
        await store.send(.toolsInstallTapped)
        await store.receive(\.toolStarted)
        await store.receive(\.toolLine)
        #expect(store.state.toolRow(.colima) == .installing("==> Fetching downloads for: colima"))
        #expect(store.state.toolRow(.docker) == .waiting)
        await store.send(.toolsCancelTapped)
        await store.receive(\.loaded)
        #expect(ended.value)
        #expect(store.state.toolInstall?.running == false && store.state.toolRow(.colima) == .missing)
        #expect(store.state.showsTools)
    }
}
