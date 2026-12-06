import DeskKit
import Foundation

/// One copyable command with its name and a line of help.
public struct CommandItem: Identifiable, Equatable, Sendable {
    public var id: String
    public var name: String
    public var line: String
    public var command: String
    public init(id: String, name: String, line: String, command: String) {
        self.id = id
        self.name = name
        self.line = line
        self.command = command
    }
}

/// A group of commands under a heading (Docker, Colima, Kubernetes).
public struct CommandGroup: Identifiable, Equatable, Sendable {
    public var id: String
    public var title: String
    public var symbol: String
    public var line: String
    public var items: [CommandItem]
    public init(id: String, title: String, symbol: String, line: String, items: [CommandItem]) {
        self.id = id
        self.title = title
        self.symbol = symbol
        self.line = line
        self.items = items
    }
}

/// The commands of one machine, as pure functions of the machine and its settings.
public enum CommandBuilder {
    public static func profileFlag(_ name: String) -> String { name == "default" ? "" : " --profile \(quote(name))" }

    /// `colima` for the default machine, `colima-<name>` for the others (Docker context and kube context alike).
    public static func contextName(_ name: String) -> String { DockerContextNaming.contextName(of: name) }

    public static func dockerSocket(_ machine: Machine) -> String {
        machine.dockerSocket ?? "$HOME/.colima/\(machine.name)/docker.sock"
    }

    /// Wraps a word in single quotes when a shell would split or expand it.
    public static func quote(_ word: String) -> String {
        let safe = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_@%+=:,./-$")
        if !word.isEmpty, word.unicodeScalars.allSatisfy({ safe.contains($0) }) { return word }
        return "'" + word.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    static func number(_ value: Double) -> String {
        value == value.rounded() ? String(Int(value)) : String(value)
    }

    /// `colima start` with the settings of the machine.
    public static func start(_ config: MachineConfig) -> String {
        var parts = ["colima start" + profileFlag(config.name)]
        parts.append("--cpus \(config.cpus)")
        parts.append("--memory \(number(config.memoryGiB))")
        parts.append("--disk \(config.diskGiB)")
        if config.rootDiskGiB != 20 { parts.append("--root-disk \(config.rootDiskGiB)") }
        parts.append("--vm-type \(config.vmType.rawValue)")
        parts.append("--runtime \(config.runtime.rawValue)")
        if config.arch != .host { parts.append("--arch \(config.arch.rawValue)") }
        parts.append("--mount-type \(config.mountType.rawValue)")
        if config.kubernetes {
            parts.append("--kubernetes")
            if let version = config.kubernetesVersion, !version.isEmpty { parts.append("--kubernetes-version \(quote(version))") }
        }
        if config.vzRosetta { parts.append("--vz-rosetta") }
        for mount in config.mounts { parts.append("--mount \(quote(mount.location + (mount.writable ? ":w" : "")))") }
        if config.networkAddress { parts.append("--network-address") }
        for server in config.dns { parts.append("--dns \(quote(server))") }
        for key in config.env.keys.sorted() { parts.append("--env \(quote("\(key)=\(config.env[key] ?? "")"))") }
        if let hostname = config.hostname, !hostname.isEmpty { parts.append("--hostname \(quote(hostname))") }
        if config.sshAgent { parts.append("--ssh-agent") }
        if config.portForwarder != .ssh { parts.append("--port-forwarder \(config.portForwarder.rawValue)") }
        parts.append(config.activate ? "--activate" : "--activate=false")
        return parts.joined(separator: " ")
    }

    /// The commands of "Get started" (as the reference app lists them): docker help, docker compose, a first container.
    public static let getStarted: [CommandItem] = [
        CommandItem(id: "start-docker", name: "Main command", line: "Build and run containers, and more.", command: "docker help"),
        CommandItem(id: "start-compose", name: "Compose", line: "Build and run multiple containers at once.", command: "docker compose"),
        CommandItem(id: "start-run", name: "Run a container", line: "Start an example server and open it at localhost.", command: "docker run -it -p 80:80 docker/getting-started"),
    ]

    public static func groups(machine: Machine, config: MachineConfig) -> [CommandGroup] {
        let name = machine.name
        let flag = profileFlag(name)
        let context = contextName(name)
        var docker: [CommandItem] = [
            CommandItem(id: "docker-context", name: "Use this machine for Docker", line: "Makes the machine the current Docker context.", command: "docker context use \(context)"),
            CommandItem(id: "docker-host", name: "Point one shell at it", line: "Sets DOCKER_HOST for the terminal you paste it in.", command: "export DOCKER_HOST=unix://\(dockerSocket(machine))"),
            CommandItem(id: "docker-once", name: "Run one command on it", line: "Lists the machine's containers without changing the context.", command: "docker --context \(context) ps"),
        ]
        if config.runtime != .docker {
            let command = config.runtime == .containerd ? "colima nerdctl\(flag) -- ps" : "colima ssh\(flag) -- incus list"
            docker = [CommandItem(id: "docker-runtime", name: "List what runs", line: "This machine uses \(config.runtime.rawValue), not Docker.", command: command)]
        }
        let colima: [CommandItem] = [
            CommandItem(id: "colima-ssh", name: "Open a shell in the machine", line: "Logs in to the virtual machine.", command: "colima ssh\(flag)"),
            CommandItem(id: "colima-start", name: "Start with these settings", line: "Starts the machine the way it is set up now.", command: start(config)),
            CommandItem(id: "colima-stop", name: "Stop the machine", line: "Stops the virtual machine and everything in it.", command: "colima stop\(flag)"),
            CommandItem(id: "colima-restart", name: "Restart the machine", line: "Stops and starts it again.", command: "colima restart\(flag)"),
            CommandItem(id: "colima-status", name: "Show its status", line: "Prints the runtime, address and socket.", command: "colima status\(flag)"),
        ]
        let kube: [CommandItem] = config.kubernetes ? [
            CommandItem(id: "kube-context", name: "Use this machine for kubectl", line: "Makes the machine's cluster the current context.", command: "kubectl config use-context \(context)"),
            CommandItem(id: "kube-once", name: "Run one command on it", line: "Lists pods without changing the context.", command: "kubectl --context \(context) get pods --all-namespaces"),
        ] : []
        return [
            CommandGroup(id: "docker", title: "Docker", symbol: "shippingbox", line: "Talk to the machine's engine from a terminal.", items: docker),
            CommandGroup(id: "colima", title: "Colima", symbol: "terminal", line: "Control the machine itself.", items: colima),
            CommandGroup(id: "kubernetes", title: "Kubernetes", symbol: "helm", line: config.kubernetes ? "Use the machine's cluster." : "Kubernetes is off on this machine.", items: kube),
        ]
    }
}
