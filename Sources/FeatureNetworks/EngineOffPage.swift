import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

// The engine-off state of a Docker page (T12): one calm state with Start in place, never a flash.
// The same file sits in FeatureNetworks, FeatureVolumes, FeatureImages, FeatureKubernetes and FeatureMonitor (a Feature cannot import another;
// CastleDesign cannot see DeskKit), so keep the copies equal.

/// A button of the engine-off state.
public enum EngineOffTap: Equatable, Sendable {
    /// Start the stopped machine in place, or try a failed start again.
    case start
    /// No machine: create the recommended default machine (D-037).
    case createDefault
    /// No machine: open the New Machine sheet with the name "default".
    case customize
    case machines
    /// Another machine runs: show this page for it.
    case showOther
    /// Colima is not installed: look again (the Machines page reads Colima again).
    case checkAgain
}

extension EngineState {
    /// What the page shows instead of its list; nil while Docker runs, and while the shell does not know yet (the page shows nothing then).
    var offKind: EngineOffKind? {
        switch self {
        case .unknown, .running: nil
        case .noColima: .noColima
        case .noMachine: .noMachine
        case let .stopped(machine, other): .stopped(machine: machine, otherRunning: other)
        case let .starting(machine, progress): .starting(machine: machine, step: progress.current?.step.runningTitle, elapsed: ElapsedText.format(progress.elapsed))
        case let .creating(machine, progress): .creating(machine: machine, step: progress.current?.step.runningTitle, elapsed: ElapsedText.format(progress.elapsed))
        case let .startFailed(machine, progress): .failed(machine: machine, message: progress.error?.message ?? "Colima stopped before Docker was running")
        }
    }

    /// Known to be off (not running and not unknown): the page does not ask Docker.
    var isKnownOff: Bool { self != .unknown && !isRunning }
}

enum EngineOffEffect {
    /// The effect of an engine-off button on `page`. Start and create report their progress through the operations (the shell's engine state);
    /// a failure shows as `.startFailed`, so the effect drops the thrown error.
    static func run<Action>(_ tap: EngineOffTap, engine: EngineState, page: Page) -> Effect<Action> {
        @Dependency(\.machinesClient) var machines
        @Dependency(\.hostClient) var host
        @Dependency(\.navigator) var navigator
        switch tap {
        case .start:
            guard let machine = engine.machine else { return .none }
            return .run { _ in try? await machines.start(machine) }
        case .createDefault:
            return .run { _ in try? await createDefaultMachine(machines: machines, host: host) }
        case .customize:
            return .run { _ in navigator.open(NavigationRequest(page: .machines, selection: "new?name=\(DefaultMachine.name)")) }
        case .machines, .checkAgain:
            return .run { _ in navigator.open(NavigationRequest(page: .machines)) }
        case .showOther:
            guard case let .stopped(_, other?) = engine else { return .none }
            return .run { _ in navigator.open(NavigationRequest(page: page, machine: other)) }
        }
    }
}

/// The engine-off state centred in the page, or nothing while the engine state is unknown.
struct EngineOffPage: View {
    let engine: EngineState
    /// What the page lists: "networks", "images", "activity".
    let noun: String
    let idPrefix: String
    let send: (EngineOffTap) -> Void
    @Dependency(\.hostClient) private var host
    @Environment(\.palette) private var p

    var body: some View {
        if let kind = engine.offKind {
            EngineOffView(kind: kind, noun: noun, idPrefix: idPrefix,
                          caption: kind == .noMachine ? DefaultMachine.caption(hostMemoryBytes: host.memoryBytes()) : nil,
                          onStart: { send(.start) }, onCreateDefault: { send(.createDefault) }, onCustomize: { send(.customize) },
                          onOpenMachines: { send(.machines) }, onShowOther: { send(.showOther) }, onCheckAgain: { send(.checkAgain) })
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(p.page)
        } else {
            p.page.frame(maxWidth: .infinity, maxHeight: .infinity).accessibilityHidden(true)
        }
    }
}

/// "Loading networks…", shown only when the load takes longer than `ResourcePhase.showLoadingAfter` (a quick load shows nothing in between).
/// The id exists only once the words show, so a flow's `expect_never <page>-loading` sees a quick load as no Loading.
struct DelayedLoading: View {
    let noun: String
    let id: String
    @State private var shown = false
    @Environment(\.isStaticRender) private var isStatic
    @Environment(\.palette) private var p

    var body: some View {
        Group {
            if shown || isStatic {
                Text(ProgressWord.loading(noun)).font(.castle(.body)).foregroundStyle(p.text2).accessibilityIdentifier(id)
            } else {
                Color.clear.accessibilityHidden(true)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .task {
            try? await Task.sleep(for: ResourcePhase<Int>.showLoadingAfter)
            shown = true
        }
    }
}
