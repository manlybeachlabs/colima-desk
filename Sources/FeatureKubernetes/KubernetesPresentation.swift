import CastleDesign
import DeskKit
import Foundation

/// Words and shapes for pods and services (pure, tested).
public enum KubernetesPresentation {
    public struct PodStatus: Equatable, Sendable {
        public var shape: StatusShape
        public var word: String
    }

    /// The clock the lists read the age from: one place, so a snapshot render can freeze it.
    nonisolated(unsafe) public static var now: Date = Date()

    public static func status(of pod: Pod) -> PodStatus {
        switch pod.phase {
        case "Running":
            pod.ready >= pod.total ? PodStatus(shape: .dot, word: "Running") : PodStatus(shape: .diamond, word: "Not ready")
        case "Succeeded": PodStatus(shape: .ring, word: "Completed")
        case "Pending", "ContainerCreating", "PodInitializing": PodStatus(shape: .arc, word: "Pending")
        case "Unknown", "Terminating": PodStatus(shape: .diamond, word: pod.phase)
        default: PodStatus(shape: .triangle, word: pod.phase)
        }
    }

    /// Kubernetes style age: 12s, 5m, 3h, 2d.
    public static func age(of date: Date, now: Date = Date()) -> String {
        let seconds = max(0, Int(now.timeIntervalSince(date)))
        switch seconds {
        case ..<60: return "\(seconds)s"
        case ..<3600: return "\(seconds / 60)m"
        case ..<86_400: return "\(seconds / 3600)h"
        default: return "\(seconds / 86_400)d"
        }
    }

    /// `80:30080/TCP, 443/TCP` (port, node port when there is one, protocol).
    public static func ports(of service: KubeService) -> String {
        guard !service.ports.isEmpty else { return "None" }
        return service.ports.map { port in
            "\(port.port)" + (port.nodePort.map { ":\($0)" } ?? "") + "/\(port.proto)"
        }.joined(separator: ", ")
    }

    public static func clusterIP(of service: KubeService) -> String {
        service.clusterIP.flatMap { $0.isEmpty ? nil : $0 } ?? "None"
    }

    /// The port Open uses when the person does not name one: the first TCP port.
    public static func openPort(of service: KubeService) -> Int? {
        service.ports.first { $0.proto == "TCP" }?.port
    }
}
