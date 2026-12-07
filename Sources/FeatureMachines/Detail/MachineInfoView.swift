import AppKit
import CastleDesign
import DeskKit
import SwiftUI

/// The values of the Info tab as (label, value, copy text) rows, in the order the view shows them.
public enum MachineInfoRows {
    public struct Row: Equatable, Sendable, Identifiable {
        public var id: String
        public var label: String
        public var value: String
        public var copyable: Bool
        public init(_ id: String, _ label: String, _ value: String, copyable: Bool = false) { self.id = id; self.label = label; self.value = value; self.copyable = copyable }
        /// The app's empty value (the Stats cards, Activity Monitor, Files say "–" for nothing), drawn quieter.
        public static let empty = "–"
    }

    public static func general(_ machine: Machine, config: MachineConfig?) -> [Row] {
        var rows = [
            Row("state", "State", machine.status.rawValue.capitalized),
            Row("runtime", "Runtime", MachineWords.runtime(machine.runtime)),
            Row("arch", "Architecture", machine.arch),
            Row("engine", "Engine", EngineWords.name(machine.vmType)),
            Row("cpus", "CPUs", "\(machine.cpus)"),
            Row("memory", "Memory", PlainSize.memory(machine.memoryBytes)),
            Row("disk", "Disk", PlainSize.wholeDisk(Int(machine.diskBytes >> 30))),
        ]
        if let config {
            rows.append(Row("root-disk", "Root disk", PlainSize.wholeDisk(config.rootDiskGiB)))
        }
        rows.append(Row("kubernetes", "Kubernetes", machine.kubernetes ? "On" + (config?.kubernetesVersion.map { " · \($0)" } ?? "") : "Off"))
        rows.append(Row("socket", "Docker socket", machine.dockerSocket ?? "Not available", copyable: machine.dockerSocket != nil))
        // No address (Krunkit, VZ without a network address; Colima may print an empty one): the app's empty value "–", no copy button.
        let address = machine.address.flatMap { $0.trimmingCharacters(in: .whitespaces).isEmpty ? nil : $0 }
        let waiting = address == nil && config?.networkAddress == true
        rows.append(Row("address", "Address", address ?? (waiting ? "Assigned when it runs" : Row.empty), copyable: address != nil))
        return rows
    }

    public static func configuration(_ config: MachineConfig) -> [Row] {
        [
            Row("mount-type", "Mount type", MachineWords.mountType(config.mountType)),
            Row("mounts", "Mounts", config.mounts.isEmpty ? "None" : config.mounts.map { $0.location + ($0.writable ? " (writable)" : "") }.joined(separator: "\n")),
            Row("rosetta", "Rosetta", config.vzRosetta ? "On" : "Off"),
            Row("network-address", "Network address", config.networkAddress ? "On" : "Off"),
            Row("dns", "DNS", config.dns.isEmpty ? "Default" : config.dns.joined(separator: ", ")),
            Row("env", "Environment", config.env.isEmpty ? "None" : config.env.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: "\n")),
            Row("hostname", "Hostname", config.hostname ?? "Default"),
            Row("ssh-agent", "SSH agent", config.sshAgent ? "Forwarded" : "Off"),
            Row("forwarder", "Port forwarder", config.portForwarder.rawValue),
        ]
    }

    public static func live(_ usage: VMUsage) -> [Row] {
        [
            Row("use-cpu", "CPU in use", "\(Int(usage.cpuPercent.rounded())) %"),
            Row("use-memory", "Memory in use", "\(PlainSize.memoryInUse(usage.memoryUsedBytes)) of \(PlainSize.memory(usage.memoryTotalBytes))"),
            // GiB like the Disk setting above ("100 GB"), not decimal bytes ("107.4 GB"): one size, one number (m3-rev-1-05).
            Row("use-disk", "Disk in use", "\(PlainSize.memory(usage.diskUsedBytes)) of \(PlainSize.memory(usage.diskTotalBytes))"),
            Row("use-uptime", "Up for", uptime(usage.uptimeSeconds)),
        ]
    }

    public static func uptime(_ seconds: Int) -> String {
        let h = seconds / 3600, m = (seconds % 3600) / 60
        if h >= 24 { return "\(h / 24) d \(h % 24) h" }
        return h > 0 ? "\(h) h \(m) min" : "\(max(m, 0)) min"
    }
}

/// The Info tab: every configuration value, the sockets and address with copy buttons, live use while the machine runs.
struct MachineInfoView: View {
    let state: MachineDetailFeature.State
    /// Turn Kubernetes on or off (the Kubernetes row's button; the page asks first for a running machine, T2, T4); nil hides it.
    var onKubernetes: ((Bool) -> Void)? = nil
    var kubernetesBusy = false
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.gapBetweenGroups) {
            if let error = state.infoError {
                NoticeBox(tint: .orange) { Text(error.message).font(.castle(.body)).accessibilityIdentifier("machines-info-error") }
            }
            group("General", MachineInfoRows.general(state.machine, config: state.config))
            if let usage = state.usage { group("In use now", MachineInfoRows.live(usage)) }
            if let config = state.config { group("Configuration", MachineInfoRows.configuration(config)) }
            if let engine = state.engine {
                group("Docker engine", [
                    .init("engine-version", "Version", "\(engine.version) · API \(engine.apiVersion)"),
                    .init("engine-os", "System", "\(engine.os) · \(engine.kernel)"),
                    .init("engine-counts", "Containers", "\(engine.running) of \(engine.containers) running · \(engine.images) images"),
                ])
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-info")
    }

    private func group(_ title: String, _ rows: [MachineInfoRows.Row]) -> some View {
        FormGroup(title) {
            ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
                FormRow(row.label, divider: index < rows.count - 1, labelWidth: 150) {
                    HStack(spacing: CastleSpace.s) {
                        Text(row.value).font(.castle(.body)).foregroundStyle(row.value == MachineInfoRows.Row.empty ? p.text3 : p.text2).multilineTextAlignment(.trailing)
                            .lineLimit(3).truncationMode(.middle)
                            .accessibilityIdentifier("machines-info-\(row.id)")
                        if row.id == "kubernetes", let onKubernetes {
                            let on = state.machine.kubernetes
                            Button(on ? "Turn Off…" : "Turn On…") { onKubernetes(!on) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                                .disabled(kubernetesBusy).help(on ? "Turn off Kubernetes for \(state.machine.name)" : "Turn on Kubernetes for \(state.machine.name)")
                                .accessibilityIdentifier("machines-kubernetes-switch")
                        }
                        if row.copyable {
                            CopyButton("Copy \(row.label)", symbol: "doc.on.doc", iconOnly: true, id: "machines-copy-\(row.id)", size: .icon) { Pasteboard.copy(row.value) }
                        }
                    }
                }
            }
        }
    }
}
