import ComposableArchitecture
import ConcurrencyExtras
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

/// Every containers-list test runs in this serialized suite: the selected machine is one in-memory shared value.
@MainActor @Suite(.serialized) struct ContainersListTests {}

/// What the page asked the Mac to do.
final class HostSpy: Sendable {
    let opened = LockIsolated<[URL]>([])
    let revealed = LockIsolated<[String]>([])
    let copied = LockIsolated<[String]>([])

    var client: HostClient {
        HostClient(openURL: { [opened] url in opened.withValue { $0.append(url) } },
                   revealInFinder: { [revealed] path in revealed.withValue { $0.append(path) } },
                   copy: { [copied] text in copied.withValue { $0.append(text) } })
    }
}

@MainActor
func makeListStore(_ scenario: Scenario = .busy20, machine: String? = "default", containers: ContainersClient? = nil, host: HostSpy = HostSpy(), clock: any Clock<Duration> = ImmediateClock(),
                   appStorage: UserDefaults? = nil, edit: (inout ContainersFeature.State) -> Void = { _ in }) -> TestStoreOf<ContainersFeature> {
    let world = World(scenario: scenario, delay: .zero, tick: .milliseconds(5))
    var state = ContainersFeature.State()
    state.$machine.withLock { $0 = machine }
    edit(&state)
    let store = TestStore(initialState: state) { ContainersFeature() } withDependencies: {
        world.clients.install(into: &$0)
        if let containers { $0.containersClient = containers }
        $0.hostClient = host.client
        $0.continuousClock = clock
        $0.date = .constant(Date(timeIntervalSinceReferenceDate: 820_000_000))
        $0.navigator = NavigatorClient(open: { _ in }, requests: { .finished })
        // Settings of this store alone (folds, the fold of the inactive rows): tests run side by side.
        $0.defaultAppStorage = appStorage ?? UserDefaults(suiteName: NSTemporaryDirectory() + "containers-test-\(UUID().uuidString)")!
    }
    store.exhaustivity = .off(showSkippedAssertions: false)
    return store
}

/// Loads the list of the store's machine.
@MainActor
func load(_ store: TestStoreOf<ContainersFeature>) async {
    await store.send(.onAppear)
    await store.receive(\.listLoaded)
}

@MainActor
func id(_ store: TestStoreOf<ContainersFeature>, _ name: String) -> String {
    store.state.containers.first { $0.name == name }?.id ?? "missing-\(name)"
}
