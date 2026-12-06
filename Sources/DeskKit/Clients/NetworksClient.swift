import Dependencies
import DependenciesMacros
import Foundation

/// Networks of one machine.
/// `liveValue` is set by the app root from DeskBackend (`NetworksClient.live(backend:)`); `previewValue` is the fake world; `testValue` fails on any call.
@DependencyClient
public struct NetworksClient: Sendable {
    public var list: @Sendable (_ machine: String) async throws -> [Network]
    public var create: @Sendable (_ machine: String, _ name: String, _ driver: String) async throws -> Network
    /// Creates a network with the New Network sheet's Advanced fields (IPv6, an IPv4 subnet); `create` is this with the defaults.
    public var createWithSpec: @Sendable (_ machine: String, _ spec: NetworkCreateSpec) async throws -> Network
    public var remove: @Sendable (_ machine: String, _ id: String) async throws -> Void
    /// Removes unused networks.
    public var prune: @Sendable (_ machine: String) async throws -> PruneResult
}

extension NetworksClient: TestDependencyKey {
    public static let testValue = NetworksClient()
    public static var previewValue: NetworksClient { PreviewWorld.value(NetworksClient.self) ?? NetworksClient() }
}

extension DependencyValues {
    public var networksClient: NetworksClient {
        get { self[NetworksClient.self] }
        set { self[NetworksClient.self] = newValue }
    }
}

/// What New Network sends: `POST /networks/create {Name, Driver, EnableIPv6, IPAM: {Config: [{Subnet}]}}`.
public struct NetworkCreateSpec: Equatable, Hashable, Codable, Sendable {
    public var name: String
    public var driver: String
    public var ipv6: Bool
    /// An IPv4 subnet in CIDR form (`172.30.30.0/24`); nil lets Docker choose.
    public var subnet: String?

    public init(name: String, driver: String = "bridge", ipv6: Bool = false, subnet: String? = nil) {
        self.name = name
        self.driver = driver
        self.ipv6 = ipv6
        self.subnet = subnet
    }

    /// True when only the name and driver differ from Docker's defaults (the plain `create` is enough).
    public var isPlain: Bool { !ipv6 && subnet == nil }

    /// True for `a.b.c.d/n` with each part 0 to 255 and n 0 to 32 (the engine checks host bits itself).
    public static func isIPv4CIDR(_ text: String) -> Bool {
        let halves = text.split(separator: "/", omittingEmptySubsequences: false)
        guard halves.count == 2, let prefix = Int(halves[1]), (0...32).contains(prefix), halves[1].allSatisfy(\.isNumber) else { return false }
        let parts = halves[0].split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 4 else { return false }
        return parts.allSatisfy { part in
            !part.isEmpty && part.count <= 3 && part.allSatisfy(\.isNumber) && (Int(part).map { (0...255).contains($0) } ?? false)
        }
    }
}
