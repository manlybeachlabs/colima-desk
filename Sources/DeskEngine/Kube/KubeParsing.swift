import DeskKit
import Foundation

/// kubectl `-o json` to the DeskKit models.
enum KubeParsing {
    typealias JSON = [String: Any]

    static func items(_ text: String) throws -> [JSON] {
        guard let data = text.data(using: .utf8), let root = try? JSONSerialization.jsonObject(with: data) as? JSON else {
            throw DeskError(.commandFailed, "kubectl printed something that is not JSON")
        }
        if let items = root["items"] as? [JSON] { return items }
        return root["metadata"] != nil ? [root] : []
    }

    static func date(_ value: Any?) -> Date {
        guard let text = value as? String else { return Date(timeIntervalSince1970: 0) }
        return parseDate(text) ?? Date(timeIntervalSince1970: 0)
    }

    static func parseDate(_ text: String) -> Date? {
        let plain = ISO8601DateFormatter()
        plain.formatOptions = [.withInternetDateTime]
        if let date = plain.date(from: text) { return date }
        // Fractional seconds beyond milliseconds (nanoseconds in `logs --timestamps`).
        let cut = text.split(separator: ".", maxSplits: 1)
        guard cut.count == 2 else { return nil }
        let zone = cut[1].drop(while: \.isNumber)
        let fractional = cut[1].prefix(while: \.isNumber).prefix(3)
        let fractionalFormatter = ISO8601DateFormatter()
        fractionalFormatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return fractionalFormatter.date(from: "\(cut[0]).\(fractional)\(zone)")
    }

    static func namespaces(_ text: String) throws -> [String] {
        try items(text).compactMap { ($0["metadata"] as? JSON)?["name"] as? String }
    }

    static func pods(_ text: String) throws -> [Pod] {
        try items(text).map { item in
            let meta = item["metadata"] as? JSON ?? [:]
            let spec = item["spec"] as? JSON ?? [:]
            let status = item["status"] as? JSON ?? [:]
            let specContainers = (spec["containers"] as? [JSON] ?? []).compactMap { $0["name"] as? String }
            let statuses = status["containerStatuses"] as? [JSON] ?? []
            var phase = status["phase"] as? String ?? "Unknown"
            for entry in statuses {
                let state = entry["state"] as? JSON ?? [:]
                if let reason = (state["waiting"] as? JSON)?["reason"] as? String {
                    phase = reason
                    break
                }
                if let reason = (state["terminated"] as? JSON)?["reason"] as? String, reason != "Completed", phase == "Running" || phase == "Failed" {
                    phase = reason
                    break
                }
            }
            if meta["deletionTimestamp"] != nil { phase = "Terminating" }
            return Pod(
                namespace: meta["namespace"] as? String ?? "default",
                name: meta["name"] as? String ?? "",
                phase: phase,
                ready: statuses.filter { $0["ready"] as? Bool == true }.count,
                total: specContainers.count,
                restarts: statuses.reduce(0) { $0 + (($1["restartCount"] as? Int) ?? 0) },
                created: date(meta["creationTimestamp"]),
                node: spec["nodeName"] as? String,
                ip: status["podIP"] as? String,
                containers: specContainers,
                labels: meta["labels"] as? [String: String] ?? [:]
            )
        }
    }

    static func services(_ text: String) throws -> [KubeService] {
        try items(text).map { item in
            let meta = item["metadata"] as? JSON ?? [:]
            let spec = item["spec"] as? JSON ?? [:]
            let status = item["status"] as? JSON ?? [:]
            let ingress = ((status["loadBalancer"] as? JSON)?["ingress"] as? [JSON])?.first
            let external = (ingress?["ip"] as? String) ?? (ingress?["hostname"] as? String) ?? (spec["externalIPs"] as? [String])?.first
            let ports = (spec["ports"] as? [JSON] ?? []).map { port in
                KubeServicePort(
                    name: port["name"] as? String,
                    port: port["port"] as? Int ?? 0,
                    targetPort: port["targetPort"].map { ($0 as? Int).map(String.init) ?? "\($0)" } ?? "",
                    nodePort: port["nodePort"] as? Int,
                    proto: port["protocol"] as? String ?? "TCP"
                )
            }
            return KubeService(
                namespace: meta["namespace"] as? String ?? "default",
                name: meta["name"] as? String ?? "",
                type: spec["type"] as? String ?? "ClusterIP",
                clusterIP: spec["clusterIP"] as? String,
                externalIP: external,
                ports: ports,
                created: date(meta["creationTimestamp"]),
                selector: spec["selector"] as? [String: String] ?? [:]
            )
        }
    }

    /// `2026-12-05T08:00:01.123456789Z text` -> time and text; a line without a time stays whole.
    static func logLine(_ line: String, stream: LogLine.Stream) -> LogLine {
        if let space = line.firstIndex(of: " "), line.first?.isNumber == true, let time = parseDate(String(line[..<space])) {
            return LogLine(stream: stream, time: time, text: String(line[line.index(after: space)...]))
        }
        return LogLine(stream: stream, time: nil, text: line)
    }
}
