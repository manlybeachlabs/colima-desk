import Foundation

/// The one notice before Kubernetes is turned on or off for a running machine, the same words everywhere it can be switched (the Kubernetes
/// pages, the Machines Edit sheet, the Info row): the machine restarts, its containers stop for about a minute and come back, and the
/// first time Colima downloads Kubernetes (T2, T4). Cancel changes nothing.
public struct KubernetesNotice: Equatable, Hashable, Sendable {
    public var machine: String
    /// True to turn Kubernetes on, false to turn it off.
    public var turningOn: Bool

    public init(machine: String, turningOn: Bool) {
        self.machine = machine
        self.turningOn = turningOn
    }

    /// "Turn on Kubernetes for default?"
    public var title: String { turningOn ? "Turn on Kubernetes for \(machine)?" : "Turn off Kubernetes for \(machine)?" }

    /// What happens, in plain words.
    public var message: String {
        let restart = "\(machine) restarts: its containers stop for about a minute and come back."
        if turningOn {
            return "\(restart) The first time, Colima downloads Kubernetes (k3s, about \(KubernetesDownload.aboutMegabytes) MB) and starts it inside \(machine)."
        }
        return "\(restart) Its pods and services stop, and kubectl commands for \(machine) stop working until Kubernetes is on again."
    }

    /// "Turn On" or "Turn Off".
    public var confirmTitle: String { turningOn ? "Turn On" : "Turn Off" }

    /// AX id of the dialog, the same on every surface (the prefix tells the surface): `<prefix>-kubernetes-on-dialog`.
    public func dialogID(_ prefix: String) -> String { "\(prefix)-kubernetes-\(turningOn ? "on" : "off")-dialog" }

    /// Said once on the step view: whose download it is (owner 2.2).
    public static let whoDownloads = "Colima downloads and starts Kubernetes; Colima Desk shows its progress."
}
