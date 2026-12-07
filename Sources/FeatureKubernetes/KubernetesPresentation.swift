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

    /// A pod that finished (a Job's, k3s's helm installs): Succeeded, Failed or Completed. The Pods page folds them (owner's last notes T2).
    public static func isFinished(_ pod: Pod) -> Bool { ["Succeeded", "Failed", "Completed"].contains(pod.phase) }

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

    /// The port Open uses when the person does not name one: the first TCP port; nil when the service cannot be opened at all.
    public static func openPort(of service: KubeService) -> Int? {
        guard cannotOpen(service) == nil else { return nil }
        return service.ports.first { $0.proto == "TCP" }?.port
    }

    /// Why a service has no active Open, in one plain line (T5), or nil when it can be opened. kubectl forwards a service's port to one of
    /// its pods, so a service without a selector (like `kubernetes`, or an ExternalName) has no pod to reach; UDP is not a web page.
    public static func cannotOpen(_ service: KubeService) -> String? {
        if service.type == "ExternalName" { return "\(service.name) points outside the cluster, so it can't be opened from here." }
        if service.selector.isEmpty { return "\(service.name) has no selector, so no pod answers for it and it can't be opened from here." }
        if !service.ports.contains(where: { $0.proto == "TCP" }) {
            return service.ports.isEmpty ? "\(service.name) has no ports to open." : "\(service.name) has only UDP ports, which a browser can't open."
        }
        return nil
    }

    /// Why one port has no active Open, or nil.
    public static func cannotOpen(_ service: KubeService, port: KubeServicePort) -> String? {
        if let reason = cannotOpen(service) { return reason }
        return port.proto == "TCP" ? nil : "\(port.proto) ports can't be opened in a browser."
    }

    /// A port-forward that failed, in plain words (never kubectl's message alone); kubectl's own text goes under Details (T5).
    public static func forwardFailure(service: String, _ error: DeskError) -> String {
        let raw = error.message.lowercased()
        if raw.contains("without a selector") || raw.contains("invalid service") {
            return "Couldn't open \(service): it has no pods behind it."
        }
        if raw.contains("no pods") || raw.contains("not running") || raw.contains("pending") {
            return "Couldn't open \(service): none of its pods is running yet. Try again when one is."
        }
        if raw.contains("address already in use") || raw.contains("unable to listen") {
            return "Couldn't open \(service): no free port on this Mac to forward it to. Try again."
        }
        return "Couldn't open \(service): kubectl could not forward its port."
    }

    /// A failed action in plain words for a toast: what failed and the likely cause, never kubectl's or Colima's message alone (ev-or1).
    public static func plainFailure(_ what: String, _ error: DeskError) -> String {
        let raw = error.message.lowercased()
        if raw.contains("not found") || raw.contains("notfound") { return "\(what): it is already gone. Press Refresh." }
        if raw.contains("connection refused") || raw.contains("unable to connect") || raw.contains("no such host") || raw.contains("timeout") || raw.contains("timed out") {
            return "\(what): Kubernetes did not answer. Check that the machine is running, then try again."
        }
        if error.code == .permissionDenied || raw.contains("forbidden") || raw.contains("unauthorized") { return "\(what): Kubernetes refused it." }
        return "\(what). Try again in a moment."
    }
}
