/// The named fake worlds (DeskFakes builds each one; the app takes `--scenario <name>`; fake-colima uses the same names).
public enum Scenario: String, CaseIterable, Codable, Sendable {
    /// Colima installed, no machine.
    case empty
    /// Colima is not installed.
    case noColima = "no-colima"
    /// Two machines, both stopped.
    case allStopped = "all-stopped"
    /// Two machines, 20 containers in 3 Compose projects plus loose ones, 12 images, 6 volumes, 4 networks.
    case busy20 = "busy-20"
    /// One running machine with three Compose projects.
    case compose3 = "compose-3"
    /// One running machine with Kubernetes on: pods and services.
    case k8sOn = "k8s-on"
    /// Every call fails with a `DeskError`.
    case error
}
