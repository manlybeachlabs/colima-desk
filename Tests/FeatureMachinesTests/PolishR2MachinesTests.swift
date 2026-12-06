import AppKit
import CastleDesign
import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureMachines

/// Round-2 polish of the Machines page: the busy row's line keeps its room, an empty address, memory in use.
struct PolishR2MachinesTests {
    /// The width the row's line gets in the 352-wide list column (MachinesListView: 8 pt list inset each side, ListRow's 8 pt insets, the
    /// 34 pt icon and 8 pt gap, the Spacer's 4 pt), less the trailing status (14 pt shape, 8 pt gap, the word at 13 pt medium).
    private func lineRoom(word: String, badges: [String]) -> CGFloat {
        let column: CGFloat = 352
        let fixed: CGFloat = 8 * 2 + 8 * 2 + 34 + 8 + 4
        let status = 14 + 8 + width(word, size: 13, weight: .medium)
        // A badge: its words at 11 pt semibold, 6 pt padding each side, 4 pt gap before it.
        let badgeRoom = badges.reduce(CGFloat(0)) { $0 + width($1, size: 11, weight: .semibold) + 12 + 4 }
        return column - fixed - status - badgeRoom
    }

    private func width(_ text: String, size: CGFloat, weight: NSFont.Weight = .regular) -> CGFloat {
        ceil((text as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: size, weight: weight)]).width)
    }

    /// Every busy line a row can show: each step at each operation, the download amounts, unpacking, with a ten-minute clock.
    private func busyRows() -> [MachineRowFacts] {
        let t0 = Date(timeIntervalSince1970: 0)
        var rows: [MachineRowFacts] = []
        for kind in [DeskOperation.Kind.create, .start, .restart, .edit] {
            // Step 4 never runs on its own: it waits its turn while Docker or Kubernetes runs (EV4-01), whose words the row shows.
            for step in MachineStep.allCases where step != .dockerCommands {
                var steps: [OperationStep] = .plan(.create, kubernetes: true, activate: true)
                steps.begin(step, at: t0)
                var op = DeskOperation(kind: kind, machine: "default", state: .running, started: t0, steps: steps)
                let machine = Machine(name: "default", status: .starting, vmType: .krunkit, kubernetes: true)
                rows.append(MachineRowFacts(machine, operation: op, dockerContext: true, now: t0.addingTimeInterval(599)))
                if step == .download {
                    op.downloadedBytes = 329_000_000
                    rows.append(MachineRowFacts(machine, operation: op, dockerContext: true, now: t0.addingTimeInterval(599)))
                    op.unpacking = true
                    rows.append(MachineRowFacts(machine, operation: op, dockerContext: true, now: t0.addingTimeInterval(599)))
                }
            }
        }
        return rows
    }

    /// While a machine is created (started, changed) the row shows no badges, so its line ("Starting machine… 1:38") is never cut: each
    /// busy line fits the room left at 1040 and 1280 (the list column is 352 wide at both), and no word anywhere ends in two ellipses.
    @Test func CASE_MCH_87_busyRowLineKeepsItsRoom() {
        for facts in busyRows() {
            #expect(facts.isBusy)
            #expect(!facts.showsBadges, "badges while busy: \(facts.line)")
            let room = lineRoom(word: facts.word, badges: [])
            #expect(width(facts.line, size: 11) <= room, "\(facts.line) (\(width(facts.line, size: 11)) pt) in \(room) pt beside \(facts.word)")
            #expect(!facts.line.contains("……"), "\(facts.line)")
        }
        // The old row: the Docker and Krunkit badges beside "Creating…" left less room than the line needs (the cut in the picture).
        let before = lineRoom(word: "Creating…", badges: ["Docker  ", "Krunkit"])
        #expect(width("Starting machine… 1:38", size: 11) > before)
        // Every step word in every form: none ends in two ellipses, and a word that ends in one is never followed by another.
        for step in MachineStep.allCases {
            for words in [step.title, step.runningTitle, step.shortTitle, step.doneTitle(machine: "default")] {
                #expect(!words.contains("……") && !words.hasSuffix("….") && !words.hasSuffix("..."), "\(words)")
            }
        }
        // At rest the badges come back.
        let idle = MachineRowFacts(Machine(name: "default", status: .running, vmType: .krunkit), operation: nil, dockerContext: true)
        #expect(idle.showsBadges)
        #expect(idle.engine == "Krunkit")
    }

    /// No address (Krunkit, VZ without a network address, or an empty one from Colima): Info says "–" with no copy button; an address keeps
    /// its copy button; a network address not yet given says so.
    @Test func CASE_MCH_88_noAddressReadsDash() {
        func address(_ machine: Machine, network: Bool? = nil) -> MachineInfoRows.Row? {
            let config = network.map { network -> MachineConfig in var c = MachineConfig(name: "v"); c.networkAddress = network; return c }
            return MachineInfoRows.general(machine, config: config).first { $0.id == "address" }
        }
        let krunkit = address(Machine(name: "k", status: .running, vmType: .krunkit))
        #expect(krunkit?.value == "–")
        #expect(krunkit?.copyable == false)
        #expect(address(Machine(name: "v", status: .running, address: ""))?.value == "–")
        #expect(address(Machine(name: "v", status: .running, address: ""))?.copyable == false)
        #expect(address(Machine(name: "v", status: .running), network: false)?.value == "–")
        #expect(address(Machine(name: "v", status: .stopped), network: true)?.value == "Assigned when it runs")
        let reachable = address(Machine(name: "v", status: .running, address: "192.168.106.2"))
        #expect(reachable?.value == "192.168.106.2")
        #expect(reachable?.copyable == true)
        // "None" is gone from the General group.
        #expect(!MachineInfoRows.general(Machine(name: "k", status: .running), config: nil).contains { $0.value == "None" })
    }

    /// Memory in use under 1 GB reads MB (the machine's process is about 50 MB; it read "0 GB"): the Stats value, the chart's axis, the
    /// inside meter and Info's "Memory in use".
    @Test func CASE_MCH_89_memoryInUseReadsMB() {
        #expect(MachineStatsText.memory(0) == "0 MB")
        #expect(MachineStatsText.memory(512 << 20) == "512 MB")
        #expect(MachineStatsText.memory(3 << 29) == "1.5 GB")
        #expect(MachineStatsText.memory(nil) == "–")
        #expect(MachineStatsText.memoryAxis(Double(256 << 20)) == "256 MB")
        #expect(MachineStatsText.used(700 << 20, of: 4 << 30) == "700 MB of 4 GB")
        let usage = VMUsage(cpuPercent: 1, memoryUsedBytes: 300 << 20, memoryTotalBytes: 4 << 30, diskUsedBytes: 20 << 30, diskTotalBytes: 100 << 30, uptimeSeconds: 1)
        #expect(MachineInfoRows.live(usage).first { $0.id == "use-memory" }?.value == "300 MB of 4 GB")
    }
}

/// Colima gone after first run (D-040): the Machines page shows first run's list; Install with Homebrew installs it, and the page reads again
/// into the empty Machines page (Create Default Machine).
@MainActor
struct PolishR2MachinesToolsTests {
    @Test func CASE_MCH_90_notInstalledShowsToolListAndInstalls() async {
        let world = World(scenario: .noColima, delay: .zero, tick: .milliseconds(10))
        let store = TestStore(initialState: MachinesFeature.State()) { MachinesFeature() } withDependencies: {
            world.clients.install(into: &$0)
            $0.hostClient.memoryBytes = { 16 << 30 }
            $0.continuousClock = TestClock()
            $0.date.now = Date(timeIntervalSince1970: 1_000_000)
        }
        store.exhaustivity = .off
        await store.send(.retry)
        await store.receive(\.listFailed)
        #expect(store.state.load == .notInstalled)
        #expect(store.state.showsTools)
        await store.send(.tools(.onAppear))
        await store.receive(\.tools.toolsRead)
        #expect(store.state.tools.row(.colima) == .missing)
        #expect(store.state.tools.canInstall)
        #expect(store.state.tools.toolsToInstall.contains(.colima))
        // The list's words are first run's.
        let model = ToolChecklistModel.page(store.state.tools)
        #expect(model.title == "What Colima Desk needs")
        #expect(model.installTitle == "Install with Homebrew")
        #expect(model.rows.first?.id == "colima")
        await store.send(.tools(.installTapped))
        await store.receive(\.tools.installEnded, timeout: .seconds(5))
        await store.receive(\.tools.delegate, timeout: .seconds(5))
        await store.receive(\.listLoaded, timeout: .seconds(5))
        #expect(store.state.load == .loaded)
        #expect(store.state.rows.isEmpty)
        #expect(!store.state.showsTools)
        await store.skipInFlightEffects(strict: false)
    }
}
