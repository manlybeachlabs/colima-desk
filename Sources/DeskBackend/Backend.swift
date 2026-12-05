import DeskEngine
import DeskKit

/// The in-process backend: a state store per machine, a poller and the Docker event intake that keep it fresh, an operation queue
/// (one operation at a time per machine, with progress and cancel), and the live implementations of every DeskKit client
/// (`Live/<Client>+Live.swift`). Built on the adapter ports, so tests and `cdesk` can run it on fake ports or the fake Colima.
/// Job BKD-T1 fills it; until then every live client throws `DeskError.notBuiltYet`.
public actor Backend {
    public let colima: (any ColimaPort)?
    /// Makes the Docker port of a machine's socket path.
    public let docker: (@Sendable (_ socketPath: String) -> any DockerPort)?
    public let kube: (any KubePort)?
    public let system: (any SystemPort)?

    public init(colima: (any ColimaPort)? = nil, docker: (@Sendable (_ socketPath: String) -> any DockerPort)? = nil, kube: (any KubePort)? = nil, system: (any SystemPort)? = nil) {
        self.colima = colima
        self.docker = docker
        self.kube = kube
        self.system = system
    }

    /// Every live client over this backend.
    public nonisolated var clients: DeskClients {
        DeskClients(machines: .live(backend: self), containers: .live(backend: self), exec: .live(backend: self), stats: .live(backend: self),
                    archive: .live(backend: self), images: .live(backend: self), volumes: .live(backend: self), networks: .live(backend: self),
                    kube: .live(backend: self), context: .live(backend: self), settings: .live(backend: self), system: .live(backend: self),
                    operations: .live(backend: self))
    }
}
