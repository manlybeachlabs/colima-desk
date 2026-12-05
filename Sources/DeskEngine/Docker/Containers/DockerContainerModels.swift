// Copyright (c) 2026 Miro Hudak. MIT License. Payload shapes adapted from colima-desktop's DockerAPIModels.
import DeskKit
import Foundation

/// Engine API payloads of the container endpoints and their mapping to DeskKit models.
extension DockerAPI {
    struct Port: Decodable {
        let iP: String?
        let privatePort: Int?
        let publicPort: Int?
        let type: String?
    }

    struct MountEntry: Decodable {
        let type: String?
        let name: String?
        let source: String?
        let destination: String?
        let rW: Bool?
    }

    struct Networks: Decodable {
        struct Network: Decodable { let iPAddress: String? }
        let networks: [String: Network]?
        let iPAddress: String?
        let ports: [String: [HostPort]?]?
    }

    struct HostPort: Decodable {
        let hostIp: String?
        let hostPort: String?
    }

    struct ContainerSummary: Decodable {
        let id: String
        let names: [String]?
        let image: String?
        let created: Int64?
        let ports: [Port]?
        let labels: [String: String]?
        let state: String?
        let status: String?
        let networkSettings: Networks?
        let mounts: [MountEntry]?
    }

    struct ContainerInspect: Decodable {
        struct Config: Decodable {
            let tty: Bool?
            let image: String?
            let cmd: [String]?
            let entrypoint: [String]?
            let env: [String]?
            let workingDir: String?
            let labels: [String: String]?
        }

        struct State: Decodable {
            struct Health: Decodable { let status: String? }
            let status: String?
            let startedAt: String?
            let finishedAt: String?
            let exitCode: Int?
            let health: Health?
        }

        struct HostConfig: Decodable {
            struct Policy: Decodable { let name: String? }
            let restartPolicy: Policy?
        }

        let id: String
        let name: String?
        let created: String?
        let config: Config?
        let state: State?
        let restartCount: Int?
        let hostConfig: HostConfig?
        let networkSettings: Networks?
        let mounts: [MountEntry]?
    }

    struct ExecCreated: Decodable {
        let id: String
    }

    struct ExecInspect: Decodable {
        let running: Bool?
        let exitCode: Int?
    }

    struct Event: Decodable {
        struct Actor: Decodable {
            let iD: String?
            let attributes: [String: String]?
        }
        let type: String?
        let action: String?
        let actor: Actor?
        let timeNano: Int64?
        let time: Int64?
    }
}

private let composeProjectLabel = "com.docker.compose.project"
private let composeServiceLabel = "com.docker.compose.service"

private func mapMounts(_ entries: [DockerAPI.MountEntry]?) -> [ContainerMount] {
    (entries ?? []).map {
        ContainerMount(type: $0.type ?? "volume", source: $0.name ?? $0.source ?? "", destination: $0.destination ?? "", readOnly: !($0.rW ?? true))
    }
}

private func networkNames(_ settings: DockerAPI.Networks?) -> [String] {
    (settings?.networks ?? [:]).keys.sorted()
}

/// Docker's status text carries the health check result: `Up 2 hours (healthy)`, `(unhealthy)`, `(health: starting)`.
func containerHealth(fromStatus status: String) -> ContainerHealth {
    if status.contains("(unhealthy)") { return .unhealthy }
    if status.contains("(healthy)") { return .healthy }
    if status.contains("(health: starting)") { return .starting }
    return .none
}

extension DockerAPI.ContainerSummary {
    var domain: Container {
        let labels = labels ?? [:]
        let status = status ?? ""
        var seen = Set<String>()
        // The engine lists a published port once per address family (0.0.0.0 and ::); keep the first.
        let bindings: [PortBinding] = (ports ?? []).compactMap { port in
            guard let container = port.privatePort else { return nil }
            let proto = port.type ?? "tcp"
            guard seen.insert("\(port.publicPort ?? 0)/\(container)/\(proto)").inserted else { return nil }
            return PortBinding(hostIP: port.publicPort == nil ? nil : port.iP, hostPort: port.publicPort, containerPort: container, proto: proto)
        }
        return Container(
            id: id,
            name: String((names?.first ?? id).drop { $0 == "/" }),
            image: image ?? "",
            state: ContainerState(rawValue: state ?? "") ?? .created,
            status: status,
            created: Date(timeIntervalSince1970: TimeInterval(created ?? 0)),
            ports: bindings,
            labels: labels,
            composeProject: labels[composeProjectLabel],
            composeService: labels[composeServiceLabel],
            health: containerHealth(fromStatus: status),
            restarts: 0,
            networks: networkNames(networkSettings),
            mounts: mapMounts(self.mounts)
        )
    }
}

extension DockerAPI.ContainerInspect {
    var domain: ContainerDetails {
        let labels = config?.labels ?? [:]
        var seen = Set<String>()
        var bindings: [PortBinding] = []
        for (key, hosts) in (networkSettings?.ports ?? [:]).sorted(by: { $0.key < $1.key }) {
            let parts = key.split(separator: "/")
            guard let container = parts.first.flatMap({ Int($0) }) else { continue }
            let proto = parts.count > 1 ? String(parts[1]) : "tcp"
            for host in (hosts ?? []) ?? [] {
                let hostPort = host.hostPort.flatMap { Int($0) }
                guard seen.insert("\(hostPort ?? 0)/\(container)/\(proto)").inserted else { continue }
                bindings.append(PortBinding(hostIP: host.hostIp, hostPort: hostPort, containerPort: container, proto: proto))
            }
        }
        let healthText = state?.health?.status ?? ""
        let container = Container(
            id: id,
            name: String((name ?? id).drop { $0 == "/" }),
            image: config?.image ?? "",
            state: ContainerState(rawValue: state?.status ?? "") ?? .created,
            status: state?.status ?? "",
            created: Self.date(created) ?? Date(timeIntervalSince1970: 0),
            ports: bindings,
            labels: labels,
            composeProject: labels[composeProjectLabel],
            composeService: labels[composeServiceLabel],
            health: ContainerHealth(rawValue: healthText) ?? .none,
            restarts: restartCount ?? 0,
            networks: networkNames(networkSettings),
            mounts: mapMounts(self.mounts)
        )
        let address = (networkSettings?.iPAddress).flatMap { $0.isEmpty ? nil : $0 }
            ?? (networkSettings?.networks ?? [:]).values.compactMap { $0.iPAddress }.first { !$0.isEmpty }
        return ContainerDetails(
            container: container,
            command: config?.cmd ?? [],
            entrypoint: config?.entrypoint ?? [],
            env: config?.env ?? [],
            workingDir: (config?.workingDir).flatMap { $0.isEmpty ? nil : $0 } ?? "/",
            ipAddress: address,
            startedAt: Self.date(state?.startedAt),
            finishedAt: Self.date(state?.finishedAt),
            exitCode: state?.exitCode,
            restartPolicy: (hostConfig?.restartPolicy?.name).flatMap { $0.isEmpty ? nil : $0 } ?? "no"
        )
    }

    /// Docker writes `0001-01-01T00:00:00Z` for "never".
    private static func date(_ text: String?) -> Date? {
        guard let text, !text.hasPrefix("0001-") else { return nil }
        return RFC3339.parse(Array(text.utf8))
    }
}
