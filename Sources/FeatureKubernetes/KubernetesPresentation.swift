import CastleDesign
import DeskKit
import Foundation

/// Words and shapes for pods and services (pure, tested).
public enum KubernetesPresentation {
    public struct PodStatus: Equatable, Sendable {
        public var shape: StatusShape
        public var word: String
    }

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

    /// The pods in the Sort & Filter menu's order: by name (then namespace), by status (problems first: failing, not ready, pending,
    /// running, completed; then name), or by age (newest first; then name).
    public static func sorted(_ pods: [Pod], by sort: KubernetesFeature.PodSort) -> [Pod] {
        func byName(_ a: Pod, _ b: Pod) -> Bool {
            let order = a.name.localizedStandardCompare(b.name)
            return order == .orderedSame ? a.namespace < b.namespace : order == .orderedAscending
        }
        switch sort {
        case .name:
            return pods.sorted(by: byName)
        case .status:
            return pods.sorted { a, b in
                let x = statusRank(a), y = statusRank(b)
                return x == y ? byName(a, b) : x < y
            }
        case .age:
            return pods.sorted { a, b in a.created == b.created ? byName(a, b) : a.created > b.created }
        }
    }

    /// Problems first: a failing pod (triangle) 0, not ready or unknown (diamond) 1, pending 2, running 3, completed 4.
    static func statusRank(_ pod: Pod) -> Int {
        switch status(of: pod).shape {
        case .triangle: 0
        case .diamond: 1
        case .arc: 2
        case .dot: 3
        default: 4
        }
    }

    /// "3m" CPU in millicores as a person reads it: "0.003 CPU" is hard; OrbStack and kubectl say "3m". The app says "0.3%" of one CPU.
    public static func cpu(millicores: Int) -> String {
        let percent = Double(millicores) / 10
        return percent < 10 ? String(format: "%.1f%%", percent) : String(format: "%.0f%%", percent)
    }

    /// The port Open uses when the person does not name one: the first TCP port.
    public static func openPort(of service: KubeService) -> Int? {
        service.ports.first { $0.proto == "TCP" }?.port
    }
}
