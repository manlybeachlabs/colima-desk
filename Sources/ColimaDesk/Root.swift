// The app root: launch options, the choice of fake or live clients, and the composition of every feature.
// After phase 0 only the coordinator edits this file.
//
//   ColimaDesk --backend fake --scenario busy-20     (development: the in-memory fake world)
//   ColimaDesk --backend live                        (the backend on the real or fake `colima`)
//   ColimaDesk                                       (no --backend: live for the release id cx.castle.colima-desk.app, fake for any other id)
//   ColimaDesk ... --first-run show|skip|auto            (auto: until the saved settings say first run is done; the fake backend skips by default)
//   ColimaDesk ... --docker-context default              (development: the fake world starts with that Docker context current)
//   ColimaDesk ... --menu-bar-panel                      (development: the window shows the drawn copy of the menu bar menu, for the smoke flow)
//   ColimaDesk ... --start-default on|off                (start the machine the app opens on; without it: the saved setting for a person's
//                                                         run, off for the fake backend and private runs, so a test launch never starts one)
//   ColimaDesk ... --appearance system|light|dark        (the appearance for this run, over the saved setting; not saved)
//   ColimaDesk ... --window-size 1040x680                (the main window's content size for this run)
import CastleDesign
import ComposableArchitecture
import DeskBackend
import DeskFakes
import DeskKit
import DeskTerminal
import FeatureCommands
import FeatureContainers
import FeatureFirstRun
import FeatureImages
import FeatureKubernetes
import FeatureMachines
import FeatureMenuBar
import FeatureMonitor
import FeatureNetworks
import FeatureSettings
import FeatureShell
import FeatureVolumes
import AppKit
import SwiftUI

// MARK: - Launch options

struct LaunchOptions: Equatable, Sendable {
    enum BackendKind: String, Sendable { case fake, live }

    var backend: BackendKind = .fake
    var scenario: Scenario = .busy20
    /// Lifecycle step delay of the fake world in milliseconds (`--fake-delay 0` for fast UI runs).
    var fakeDelayMilliseconds = 400
    /// When the first-run screen shows: `auto` follows the saved settings; nil picks `skip` on the fake backend (its world starts with
    /// first run not done, which would cover every page in the smoke flows) and `auto` on the live one.
    var firstRun: FirstRunMode?
    /// The Docker context that starts as the current one on the fake backend (`--docker-context default`: Docker not on Colima).
    var dockerContext: String?
    /// The window shows `MenuBarPanel` (the menu bar menu is the system's and has no accessibility tree in the window).
    var menuBarPanel = false
    /// `--start-default on|off`; nil: the saved setting (person's run) or off (fake backend, private run).
    var startDefault: Bool?
    /// `--appearance`: this run's appearance over the saved one.
    var appearance: DeskSettings.Appearance?
    /// `--window-size WxH`: the main window's size for this run.
    var windowSize: CGSize?

    enum FirstRunMode: String, Sendable { case show, skip, auto }

    /// The first-run rule in force.
    var firstRunMode: FirstRunMode { firstRun ?? (backend == .fake ? .skip : .auto) }

    /// Start on open in force: the flag, else off for a fake backend or a private run (tests and smoke flows never start a machine they
    /// did not ask for), else nil (the saved setting decides).
    func startDefaultRule(privateRun: Bool) -> Bool? {
        if let startDefault { return startDefault }
        return backend == .fake || privateRun ? false : nil
    }

    /// `1040x680` → 1040 x 680 (each side at least 200).
    static func size(_ text: String) -> CGSize? {
        let parts = text.lowercased().split(separator: "x").compactMap { Double($0) }
        guard parts.count == 2, parts[0] >= 200, parts[1] >= 200 else { return nil }
        return CGSize(width: parts[0], height: parts[1])
    }

    /// The bundle id of the build handed to a person (D-036). Only that build talks to the person's own Colima when started with no
    /// `--backend` (from Finder, the Dock, Login Items); every other build (the test id `cx.castle.colima-desk.test`, `swift run`)
    /// starts on the in-memory fake world, so a test or dev launch that forgets `--backend` never reaches a real Colima.
    static let releaseBundleIdentifier = "cx.castle.colima-desk.app"

    /// The backend when no `--backend` is given: live for the release build, fake for every other bundle id.
    static func defaultBackend(bundleIdentifier: String?) -> BackendKind {
        bundleIdentifier == releaseBundleIdentifier ? .live : .fake
    }

    /// Reads `--backend fake|live`, `--scenario <name>` and `--fake-delay <ms>`; unknown arguments (the ones macOS adds) are ignored.
    /// Without `--backend`, the default follows the bundle id (`defaultBackend`).
    static func parse(_ arguments: [String], bundleIdentifier: String? = Bundle.main.bundleIdentifier) -> LaunchOptions {
        var options = LaunchOptions()
        options.backend = defaultBackend(bundleIdentifier: bundleIdentifier)
        var index = arguments.startIndex
        while index < arguments.endIndex {
            let argument = arguments[index]
            let next = arguments.index(after: index) < arguments.endIndex ? arguments[arguments.index(after: index)] : nil
            switch argument {
            case "--backend":
                if let value = next.flatMap(BackendKind.init(rawValue:)) { options.backend = value } else { warn("--backend takes fake or live") }
                index += 1
            case "--scenario":
                if let value = next.flatMap(Scenario.init(rawValue:)) { options.scenario = value } else {
                    warn("--scenario takes one of: \(Scenario.allCases.map(\.rawValue).joined(separator: ", "))")
                }
                index += 1
            case "--first-run":
                if let value = next.flatMap(FirstRunMode.init(rawValue:)) { options.firstRun = value } else { warn("--first-run takes show, skip or auto") }
                index += 1
            case "--docker-context":
                options.dockerContext = next
                index += 1
            case "--menu-bar-panel":
                options.menuBarPanel = true
            case "--start-default":
                switch next {
                case "on": options.startDefault = true
                case "off": options.startDefault = false
                default: warn("--start-default takes on or off")
                }
                index += 1
            case "--appearance":
                if let value = next.flatMap(DeskSettings.Appearance.init(rawValue:)) { options.appearance = value } else { warn("--appearance takes system, light or dark") }
                index += 1
            case "--window-size":
                if let value = next.flatMap(size) { options.windowSize = value } else { warn("--window-size takes WIDTHxHEIGHT, e.g. 1040x680") }
                index += 1
            case "--fake-delay":
                if let value = next.flatMap(Int.init) { options.fakeDelayMilliseconds = max(0, value) }
                index += 1
            default:
                break
            }
            index += 1
        }
        return options
    }

    private static func warn(_ text: String) {
        FileHandle.standardError.write(Data("ColimaDesk: \(text)\n".utf8))
    }
}

// MARK: - Clients

enum RootClients {
    /// Every client for the chosen backend, and the live viewer the main window reports to.
    /// The app's one store of small UI memory (Containers folds, the Logs tab's wrap and text size): the app's settings suite, a private
    /// run's own suite (`Backend.settingsDefaults`), never the standard domain. Every store gets it (`installAppStorage`): the main window's
    /// and each item window's (Open in New Window; ps-prefs: an item window without it wrote to the test id's own domain).
    /// Made on first use, on the main thread (the main store's setup, an item window, a test on the main actor); UserDefaults is thread-safe.
    nonisolated(unsafe) static let appStorage: UserDefaults =
        Backend.settingsDefaults(fake: MainActor.assumeIsolated { ColimaDeskApp.options.backend == .fake })

    static func installAppStorage(into values: inout DependencyValues) {
        values.defaultAppStorage = appStorage
    }

    static func make(_ options: LaunchOptions) -> (clients: DeskClients, liveViewer: LiveViewerClient) {
        // Also the default of anything built outside a store's dependencies (a `@Shared(.appStorage)` made in a view): never `.standard`.
        // Once, in the app only, before any dependency is read (ColimaDeskApp.made is read first by the main store's setup).
        prepareDependencies { installAppStorage(into: &$0) }
        // The app opens no documents: a launch flag's value must never be taken for a file to open. Foundation reads `--flag value`
        // pairs into the argument domain, so after a flag with no value (`--menu-bar-panel --scenario two-running`) the value is left
        // over, AppKit opens it as a file and SwiftUI then shows no window at launch (smoke menubar-context: no window within 20 s).
        UserDefaults.standard.register(defaults: ["NSTreatUnknownArgumentsAsOpen": "NO"])
        keepPrivateRunsOffTheAccount(options)
        switch options.backend {
        case .fake:
            let world = World(scenario: options.scenario, delay: .milliseconds(options.fakeDelayMilliseconds), currentDockerContext: options.dockerContext)
            world.installAsPreview()
            return (world.clients, .none)
        case .live:
            let backend = Backend.live()
            startLive(backend)
            return (backend.clients, LiveViewerClient(begin: { await backend.beginLive("window") }, end: { await backend.endLive("window") }))
        }
    }

    /// A fake backend or a private run (dev, test, smoke on the fakes) does not save window restoration to the person's account: the
    /// registration domain is never written to disk, and it switches the app's own restoration off.
    static func keepPrivateRunsOffTheAccount(_ options: LaunchOptions, environment: [String: String] = ProcessInfo.processInfo.environment) {
        guard windowRestorationOff(options, environment: environment) else { return }
        UserDefaults.standard.register(defaults: ["NSQuitAlwaysKeepsWindows": false])
        NSWindow.allowsAutomaticWindowTabbing = false
        // No window frame or status item autosave in the app's real domain either (L-42): see PrivateAutosave.
        MainActor.assumeIsolated { PrivateAutosave.install() }
    }

    static func windowRestorationOff(_ options: LaunchOptions, environment: [String: String]) -> Bool {
        options.backend == .fake || Backend.isPrivateRun(environment: environment)
    }

    /// The live backend polls and follows Docker events while the app runs (fast while the main window shows: `LiveViewerClient`), and
    /// stops every port forward when the app quits (kubectl would outlive it).
    nonisolated(unsafe) private static var signalSources: [DispatchSourceSignal] = []

    private static func startLive(_ backend: Backend) {
        Task {
            await backend.startPolling()
        }
        // SIGTERM and SIGINT end the forwards too (kubectl would outlive the app, holding its port), then the app exits.
        for number in [SIGTERM, SIGINT] {
            signal(number, SIG_IGN)
            let source = DispatchSource.makeSignalSource(signal: number, queue: .global())
            source.setEventHandler {
                let done = DispatchSemaphore(value: 0)
                Task.detached {
                    await backend.stopAllPortForwards()
                    done.signal()
                }
                _ = done.wait(timeout: .now() + .seconds(3))
                exit(0)
            }
            source.resume()
            signalSources.append(source)
        }
        NotificationCenter.default.addObserver(forName: NSApplication.willTerminateNotification, object: nil, queue: nil) { _ in
            let done = DispatchSemaphore(value: 0)
            Task.detached {
                await backend.stopPolling()
                await backend.stopAllPortForwards()
                done.signal()
            }
            _ = done.wait(timeout: .now() + .seconds(3))
        }
    }
}

