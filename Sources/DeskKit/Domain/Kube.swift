import Foundation

/// A Kubernetes pod.
public struct Pod: Identifiable, Equatable, Hashable, Codable, Sendable {
    public var namespace: String
    public var name: String
    /// `Running`, `Pending`, `Succeeded`, `Failed`, `Unknown` (and `CrashLoopBackOff` etc. from container states).
    public var phase: String
    /// Ready containers and all containers, e.g. 1 and 1.
    public var ready: Int
    public var total: Int
    public var restarts: Int
    public var created: Date
    public var node: String?
    public var ip: String?
    public var containers: [String]
    public var labels: [String: String]

    public var id: String { "\(namespace)/\(name)" }

    public init(namespace: String, name: String, phase: String, ready: Int, total: Int, restarts: Int = 0, created: Date, node: String? = nil, ip: String? = nil,
                containers: [String] = [], labels: [String: String] = [:]) {
        self.namespace = namespace
        self.name = name
        self.phase = phase
        self.ready = ready
        self.total = total
        self.restarts = restarts
        self.created = created
        self.node = node
        self.ip = ip
        self.containers = containers
        self.labels = labels
    }
}

/// A port of a Kubernetes service.
public struct KubeServicePort: Equatable, Hashable, Codable, Sendable {
    public var name: String?
    public var port: Int
    public var targetPort: String
    public var nodePort: Int?
    public var proto: String

    public init(name: String? = nil, port: Int, targetPort: String, nodePort: Int? = nil, proto: String = "TCP") {
        self.name = name
        self.port = port
        self.targetPort = targetPort
        self.nodePort = nodePort
        self.proto = proto
    }
}

/// A Kubernetes service.
public struct KubeService: Identifiable, Equatable, Hashable, Codable, Sendable {
    public var namespace: String
    public var name: String
    /// `ClusterIP`, `NodePort`, `LoadBalancer`, `ExternalName`.
    public var type: String
    public var clusterIP: String?
    public var externalIP: String?
    public var ports: [KubeServicePort]
    public var created: Date
    public var selector: [String: String]

    public var id: String { "\(namespace)/\(name)" }

    public init(namespace: String, name: String, type: String = "ClusterIP", clusterIP: String? = nil, externalIP: String? = nil, ports: [KubeServicePort] = [],
                created: Date, selector: [String: String] = [:]) {
        self.namespace = namespace
        self.name = name
        self.type = type
        self.clusterIP = clusterIP
        self.externalIP = externalIP
        self.ports = ports
        self.created = created
        self.selector = selector
    }
}

/// The kinds of Kubernetes objects the app deletes.
public enum KubeObjectKind: String, Codable, Sendable, CaseIterable {
    case pod, service
}

/// A running `kubectl port-forward`.
public struct PortForward: Identifiable, Equatable, Hashable, Codable, Sendable {
    public var id: String
    public var machine: String
    public var namespace: String
    public var service: String
    public var localPort: Int
    public var remotePort: Int

    public init(id: String, machine: String, namespace: String, service: String, localPort: Int, remotePort: Int) {
        self.id = id
        self.machine = machine
        self.namespace = namespace
        self.service = service
        self.localPort = localPort
        self.remotePort = remotePort
    }

    public var url: String { "http://localhost:\(localPort)" }
}
