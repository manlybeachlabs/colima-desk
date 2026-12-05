import DeskKit
import Foundation

// The host, settings and contexts.
extension World {
    func listDockerContexts() throws -> [DeskContext] {
        try check()
        return dockerContexts
    }

    func useDockerContext(_ name: String) throws {
        try check()
        guard dockerContexts.contains(where: { $0.name == name }) else { throw DeskError(.invalidInput, "No Docker context \(name)") }
        for i in dockerContexts.indices { dockerContexts[i].isCurrent = dockerContexts[i].name == name }
    }

    func listKubeContexts() throws -> [DeskContext] {
        try check()
        return kubeContexts
    }

    func useKubeContext(_ name: String) throws {
        try check()
        guard kubeContexts.contains(where: { $0.name == name }) else { throw DeskError(.invalidInput, "No Kubernetes context \(name)") }
        for i in kubeContexts.indices { kubeContexts[i].isCurrent = kubeContexts[i].name == name }
    }

    func loadSettings() throws -> DeskSettings {
        try check()
        return settings
    }

    func saveSettings(_ new: DeskSettings) throws {
        try check()
        settings = new
    }

    func colimaPath() throws -> String? {
        try check()
        return colimaInstalled ? "/opt/homebrew/bin/colima" : nil
    }
}

extension ContextClient {
    public static func fake(_ world: World) -> Self {
        ContextClient(
            dockerContexts: { try await world.listDockerContexts() },
            useDocker: { try await world.useDockerContext($0) },
            kubeContexts: { try await world.listKubeContexts() },
            useKube: { try await world.useKubeContext($0) }
        )
    }
}

extension World {
    func loginItemState() throws -> Bool { try check(); return loginItem }
    func setLoginItem(_ on: Bool) throws { try check(); loginItem = on }
}

extension SettingsClient {
    public static func fake(_ world: World) -> Self {
        SettingsClient(
            load: { try await world.loadSettings() },
            save: { try await world.saveSettings($0) },
            launchAtLogin: { try await world.loginItemState() },
            setLaunchAtLogin: { on in try await world.setLoginItem(on) }
        )
    }
}

extension SystemClient {
    public static func fake(_ world: World) -> Self {
        SystemClient(
            colimaPath: { try await world.colimaPath() },
            hostResources: {
                try await world.check()
                return HostResources(cpuCount: 10, memoryBytes: 32 << 30, diskFreeBytes: 412 << 30)
            }
        )
    }
}
