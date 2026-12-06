import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureMachines

/// Krunkit as the default engine (D-039, T13): the empty page's caption and line, the one-click choice, Install Krunkit only when pressed,
/// the sheet's Engine row, the badge and the Info row.
@MainActor
@Suite struct EngineChoiceTests {
    private func emptyPage(_ capability: EngineCapability, world: World? = nil,
                           tweak: @escaping (inout DependencyValues) -> Void = { _ in }) async -> (TestStoreOf<MachinesFeature>, LockIsolated<[MachineConfig]>) {
        let created = LockIsolated<[MachineConfig]>([])
        let world = world ?? World(scenario: .empty, delay: .zero, tick: .milliseconds(10))
        await world.setEngineCapability(capability)
        let store = TestStore(initialState: MachinesFeature.State(load: .loaded, machines: [])) { MachinesFeature() } withDependencies: {
            world.clients.install(into: &$0)
            $0.machinesClient.list = { [] }
            $0.machinesClient.create = { config in created.withValue { $0.append(config) } }
            $0.contextClient.dockerContexts = { [] }
            $0.hostClient.memoryBytes = { 16 << 30 }
            $0.date.now = Date(timeIntervalSince1970: 0)
            $0.continuousClock = TestClock()
            tweak(&$0)
        }
        store.exhaustivity = .off
        await store.send(.engine(.load(refresh: false)))
        await store.receive(\.engine.loaded)
        return (store, created)
    }

    /// An eligible Mac: the caption names the lightweight engine and the sizes as limits, the line says what it gives with an (i), Apple
    /// Virtualization is one click away, and Create Default Machine makes a Krunkit machine (no Rosetta).
    @Test func CASE_ENG_10_eligibleCreateMakesKrunkit() async {
        let (store, created) = await emptyPage(.eligible)
        #expect(store.state.engine.caption(hostMemoryBytes: 16 << 30)
                == "2 CPUs · 4 GB memory limit · 100 GB disk limit · Lightweight engine (Krunkit)\nabout 300 MB to download, 1 to 5 minutes")
        #expect(store.state.engine.line == "Gives unused memory back to your Mac. Intel-only images and folder sharing are slower.")
        #expect(EngineWords.krunkitDetails.contains { $0.hasPrefix("Intel-only (amd64) images run through emulation: slower, and some may not work") })
        #expect(EngineWords.krunkitDetails.contains("Read-only folder shares are not a security boundary.") && !(store.state.engine.line ?? "").contains("Read-only"))
        #expect(store.state.engine.showsInfo && store.state.engine.showsUseVZ && !store.state.engine.blocked)
        await store.send(.engine(.infoTapped)) { $0.engine.infoShown = true }
        await store.send(.createDefaultTapped)
        await store.receive(\.createDefault)
        await store.receive(\.createFinished)
        #expect(created.value.map(\.vmType) == [.krunkit])
        #expect(created.value.first?.vzRosetta == false && created.value.first?.mountType == .sshfs && created.value.first?.activate == true)
        await store.skipInFlightEffects(strict: false)
    }

    /// "Use Apple Virtualization instead" switches this create to vz with Rosetta; "Use Krunkit instead" goes back.
    @Test func CASE_ENG_11_useAppleVirtualizationInstead() async {
        let (store, created) = await emptyPage(.eligible)
        await store.send(.engine(.useVZTapped)) { $0.engine.chosen = .vz }
        #expect(store.state.engine.caption(hostMemoryBytes: 16 << 30).contains("· Apple Virtualization engine\n"))
        #expect(store.state.engine.line == "Runs Intel (amd64) images with Rosetta." && store.state.engine.showsUseKrunkit && !store.state.engine.showsInfo)
        await store.send(.createDefaultTapped)
        await store.receive(\.createFinished)
        #expect(created.value.map(\.vmType) == [.vz] && created.value.first?.vzRosetta == true)
        await store.send(.engine(.useKrunkitTapped)) { $0.engine.chosen = .krunkit }
        await store.skipInFlightEffects(strict: false)
    }

    /// Krunkit not installed: the page says so, Create waits, Install Krunkit runs only when pressed, shows Homebrew's lines in steps, reads
    /// the Mac again and the create then makes Krunkit.
    @Test func CASE_ENG_12_installKrunkitOnlyWhenPressed() async {
        let world = World(scenario: .empty, delay: .zero, tick: .milliseconds(10))
        let (store, created) = await emptyPage(.krunkitMissing, world: world)
        #expect(store.state.engine.line == "Krunkit isn't installed." && store.state.engine.blocked)
        #expect(store.state.engine.showsInstall && store.state.engine.showsUseVZ && !store.state.engine.showsInfo)
        await store.send(.createDefaultTapped)
        #expect(created.value.isEmpty)
        #expect(await world.engineClient().capability(false).missing == .krunkit, "nothing installs by itself")
        await store.send(.engine(.installTapped))
        await store.receive(\.engine.installFinished, timeout: .seconds(5))
        #expect(store.state.engine.install?.lines == World.brewInstallKrunkitLines)
        // brew is done, the Mac is read again: the install keeps its place, never "Krunkit isn't installed." with Install Krunkit (EV3-02).
        #expect(store.state.engine.line == "Checking Krunkit…", "\(String(describing: store.state.engine.line))")
        #expect(!store.state.engine.showsInstall && !store.state.engine.showsUseVZ)
        #expect(EngineLineView.installRows(store.state.engine.install!).map(\.status) == [.done, .running])
        await store.receive(\.engine.loaded)
        #expect(EngineLineView.installRows(store.state.engine.install!).map(\.status) == [.done, .done])
        #expect(store.state.engine.line == EngineWords.krunkitLine)
        #expect(store.state.engine.capability?.isEligible == true && !store.state.engine.blocked)
        await store.send(.createDefaultTapped)
        await store.receive(\.createFinished)
        #expect(created.value.map(\.vmType) == [.krunkit])
        await store.skipInFlightEffects(strict: false)
    }

    /// Without Homebrew the command shows to copy; a failed install says why and Create still waits.
    @Test func CASE_ENG_13_noHomebrewShowsTheCommand() async {
        let copied = LockIsolated<[String]>([])
        let (store, _) = await emptyPage(EngineCapability(missing: .krunkit, rosetta: true, brewPath: nil)) {
            $0.hostClient.copy = { text in copied.withValue { $0.append(text) } }
        }
        #expect(store.state.engine.showsCopyCommand && !store.state.engine.showsInstall)
        await store.send(.engine(.copyCommandTapped)) { $0.engine.copied = true }
        await store.finish(timeout: .seconds(2))
        #expect(copied.value == ["brew install krunkit"])
        var failed = DefaultEngineFeature.Install(lines: ["==> Fetching downloads for: krunkit"], running: false, error: "brew install krunkit failed (exit 1)")
        #expect(EngineLineView.installRows(failed).map(\.status) == [.failed, .waiting])
        failed.lines.append("==> Pouring krunkit")
        #expect(EngineLineView.installRows(failed).map(\.status) == [.done, .failed])
    }

    /// Not eligible (macOS 13): Apple Virtualization with one line saying why; no Install, Check Again reads the Mac again.
    @Test func CASE_ENG_14_notEligibleUsesAppleVirtualizationWithTheReason() async {
        let (store, created) = await emptyPage(EngineCapability(missing: .macOS, rosetta: true, brewPath: "/opt/homebrew/bin/brew"))
        #expect(store.state.engine.vmType == .vz && !store.state.engine.blocked && !store.state.engine.showsInstall && !store.state.engine.showsUseKrunkit)
        #expect(store.state.engine.line == "Krunkit needs macOS 14, so new machines use Apple Virtualization." && store.state.engine.showsCheckAgain)
        #expect(store.state.engine.caption(hostMemoryBytes: 16 << 30).contains("Apple Virtualization engine"))
        await store.send(.createDefaultTapped)
        await store.receive(\.createFinished)
        #expect(created.value.map(\.vmType) == [.vz] && created.value.first?.vzRosetta == true)
        let intel = DefaultEngineFeature.State(capability: EngineCapability(missing: .appleSilicon))
        #expect(intel.line == "Krunkit needs an Apple silicon Mac, so new machines use Apple Virtualization." && intel.config(hostMemoryBytes: 16 << 30, activate: true).vzRosetta == false)
        await store.skipInFlightEffects(strict: false)
    }

    /// Customize… opens the sheet on the engine the page shows (a vz choice holds).
    @Test func CASE_ENG_15_customizeKeepsThePageEngine() async {
        let (store, _) = await emptyPage(.eligible)
        await store.send(.customizeDefaultTapped)
        await store.receive(\.newMachinePrefilled)
        #expect(store.state.sheet?.config.vmType == .krunkit && store.state.sheet?.engine.capability == .eligible)
        await store.send(.sheet(.dismiss))
        await store.send(.engine(.useVZTapped))
        await store.send(.customizeDefaultTapped)
        await store.receive(\.newMachinePrefilled)
        #expect(store.state.sheet?.config.vmType == .vz && store.state.sheet?.config.vzRosetta == true)
    }

    /// The row's badge and value name the engine; the Info tab says "Engine  Lightweight (Krunkit)".
    @Test func CASE_ENG_16_engineShowsInTheRowAndInfo() {
        let machine = Machine(name: "lite", status: .running, vmType: .krunkit)
        let facts = MachineRowFacts(machine, operation: nil, dockerContext: false)
        #expect(facts.engine == "Krunkit" && MachineRowFacts.accessibilityValue(facts) == "Running, Krunkit engine")
        #expect(MachineRowFacts(Machine(name: "a", status: .stopped, vmType: .qemu), operation: nil, dockerContext: false).engine == "QEMU")
        #expect(MachineRowFacts(Machine(name: "b", status: .stopped), operation: nil, dockerContext: false).engine == "VZ")
        let row = MachineInfoRows.general(machine, config: nil).first { $0.id == "engine" }
        #expect(row?.label == "Engine" && row?.value == "Lightweight (Krunkit)")
        var state = MachinesFeature.State(load: .loaded)
        state.creating["lite"] = .recommended(name: "lite", hostMemoryBytes: 16 << 30, activate: false, engine: .eligible)
        #expect(state.rows.first?.vmType == .krunkit, "the placeholder row of a create shows its engine")
    }
}

/// The sheet's Engine row (D-039).
@MainActor
@Suite struct SheetEngineTests {
    private let host = HostResources(cpuCount: 10, memoryBytes: 32 << 30, diskFreeBytes: 400 << 30)

    private func sheet(_ capability: EngineCapability, mode: MachineSheetFeature.Mode = .create, world: World? = nil) async -> TestStoreOf<MachineSheetFeature> {
        let world = world ?? World(scenario: .busy20, delay: .zero, tick: .milliseconds(10))
        await world.setEngineCapability(capability)
        let store = TestStore(initialState: MachineSheetFeature.State(mode: mode)) { MachineSheetFeature() } withDependencies: {
            world.clients.install(into: &$0)
            $0.systemClient.hostResources = { [host] in host }
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        return store
    }

    /// A new machine starts on Krunkit (recommended) on an eligible Mac; Compatibility brings the Rosetta toggle and Rosetta; QEMU sshfs.
    @Test func CASE_ENG_20_newMachineStartsOnKrunkit() async {
        let store = await sheet(.eligible)
        #expect(store.state.config.vmType == .krunkit && !store.state.config.vzRosetta && store.state.engineUnavailable(.krunkit) == nil)
        #expect(MachineFlags.summary(store.state.config).contains("--vm-type krunkit") && !MachineFlags.summary(store.state.config).contains("rosetta"))
        await store.send(.vmTypeChanged(.vz))
        #expect(store.state.config.vmType == .vz && store.state.config.vzRosetta && store.state.rosettaAllowed)
        await store.send(.vmTypeChanged(.qemu))
        #expect(store.state.config.mountType == .sshfs && !store.state.config.vzRosetta)
        await store.send(.vmTypeChanged(.krunkit))
        #expect(store.state.config.mountType == .sshfs && store.state.mountTypes == [.sshfs], "krunkit starts only with sshfs")
        await store.send(.vmTypeChanged(.vz))
        #expect(store.state.config.mountType == .virtiofs)
    }

    /// Krunkit missing: the Krunkit choice is off with "Krunkit isn't installed", the machine starts on vz, Install Krunkit makes it
    /// available and moves the new machine to Krunkit.
    @Test func CASE_ENG_21_sheetOffersInstallKrunkit() async {
        let store = await sheet(.krunkitMissing)
        #expect(store.state.config.vmType == .vz && store.state.engineUnavailable(.krunkit) == "Krunkit isn't installed")
        await store.send(.vmTypeChanged(.krunkit))
        #expect(store.state.config.vmType == .vz, "an engine the Mac cannot give is not chosen")
        #expect(store.state.engine.showsInstall)
        await store.send(.engine(.installTapped))
        await store.receive(\.engine.installFinished, timeout: .seconds(5))
        await store.receive(\.engine.loaded)
        await store.receive(\.vmTypeChanged)
        #expect(store.state.config.vmType == .krunkit && store.state.engineUnavailable(.krunkit) == nil)
    }

    /// Not eligible: Krunkit off with the reason, the machine on vz.
    @Test func CASE_ENG_22_notEligibleSheet() async {
        let store = await sheet(EngineCapability(missing: .appleSilicon))
        #expect(store.state.config.vmType == .vz && store.state.engineUnavailable(.krunkit) == "Needs an Apple silicon Mac" && !store.state.engine.showsInstall)
    }

    /// Edit shows the engine read-only; a change is refused (existing machines never change engine).
    @Test func CASE_ENG_23_editKeepsTheEngine() async {
        let world = World(scenario: .busy20, delay: .zero, tick: .milliseconds(10))
        let store = TestStore(initialState: MachineSheetFeature.State(mode: .edit("default"))) { MachineSheetFeature() } withDependencies: {
            world.clients.install(into: &$0)
            $0.systemClient.hostResources = { [host] in host }
            $0.machinesClient.config = { name in MachineConfig(name: name, vmType: .krunkit) }
            $0.engineClient = .constant(.eligible)
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.loaded)
        await store.send(.vmTypeChanged(.vz))
        #expect(store.state.config.vmType == .krunkit && store.state.engine.capability == nil)
        #expect(EngineWords.fixedNote == "The engine is chosen when a machine is created. Make a new machine to use another.")
    }
}

extension World {
    func engineClient() -> EngineClient { .fake(self) }
}
