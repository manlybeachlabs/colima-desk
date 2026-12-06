import ConcurrencyExtras
import Dependencies
import DependenciesMacros
import Foundation
import Sharing

/// The pages of the main window (the sidebar items). The raw value is the page's slug: the page root's accessibility id is `page-<slug>`.
public enum Page: String, CaseIterable, Codable, Sendable {
    case containers, machines, images, volumes, networks, kubernetes, monitor, commands, about, settings
}

/// A request to show a page, optionally with an item selected (a container id, a machine name, an image id, `pods/<ns>/<name>` or `services/<ns>/<name>` on the kubernetes page ...).
public struct NavigationRequest: Equatable, Hashable, Codable, Sendable {
    public var page: Page
    public var selection: String?
    /// Switch to this machine first; nil keeps the selected machine.
    public var machine: String?

    public init(page: Page, selection: String? = nil, machine: String? = nil) {
        self.page = page
        self.selection = selection
        self.machine = machine
    }
}

/// Cross-page jumps: a feature opens a page; the shell listens and shows it.
/// Example: the Volumes page opens the container that uses a volume with `navigator.open(.init(page: .containers, selection: id))`.
@DependencyClient
public struct NavigatorClient: Sendable {
    public var open: @Sendable (_ request: NavigationRequest) -> Void
    /// Every request from now on, until cancelled (the shell's reducer listens).
    public var requests: @Sendable () -> AsyncStream<NavigationRequest> = { .finished }
}

/// The in-process navigator behind `NavigatorClient.liveValue` (and the preview value): fans each request out to every listener.
public final class Navigator: Sendable {
    private let listeners = LockIsolated<[UUID: AsyncStream<NavigationRequest>.Continuation]>([:])

    public init() {}

    public func open(_ request: NavigationRequest) {
        for continuation in listeners.value.values { continuation.yield(request) }
    }

    public func requests() -> AsyncStream<NavigationRequest> {
        let (stream, continuation) = AsyncStream<NavigationRequest>.makeStream()
        let id = UUID()
        listeners.withValue { $0[id] = continuation }
        continuation.onTermination = { [listeners] _ in listeners.withValue { _ = $0.removeValue(forKey: id) } }
        return stream
    }

    public var client: NavigatorClient {
        NavigatorClient(open: { [self] in open($0) }, requests: { [self] in requests() })
    }
}

extension NavigatorClient: DependencyKey {
    public static let liveValue = Navigator().client
    public static let previewValue = Navigator().client
    public static let testValue = NavigatorClient()
}

extension DependencyValues {
    public var navigator: NavigatorClient {
        get { self[NavigatorClient.self] }
        set { self[NavigatorClient.self] = newValue }
    }
}

// MARK: - Selected machine

extension SharedKey where Self == InMemoryKey<String?>.Default {
    /// The machine every page works on (the title-row picker): `@Shared(.selectedMachine) var machine: String?`.
    /// nil until the shell picks one (the default machine, else the first running one).
    public static var selectedMachine: Self {
        Self[.inMemory("selectedMachine"), default: nil]
    }
}
