import DeskKit
import Foundation

/// The host adapter (SystemPort): colima path, host resources, Docker and Kubernetes contexts, settings, launch at login.
/// Plain async Swift; every error thrown is a DeskError. Everything it reads or writes comes from its `HostEnvironment`
/// (private homes in tests and in `cdesk` flows), its settings suite and its login item port.
public struct SystemAdapter: SystemPort {
    public typealias HostProbe = @Sendable (_ home: String) throws -> HostResources

    private let environment: HostEnvironment
    private let settings: SettingsStore
    private let loginItem: any LoginItemControlling
    private let locator: ColimaPathLocator
    private let probe: HostProbe

    /// The settings suite and the login item default to what the run allows (`PrivateRun`): a private run never reaches the person's
    /// real settings domain or the system's login items.
    public init(environment: HostEnvironment = .current, settingsSuite: String? = nil,
                loginItem: (any LoginItemControlling)? = nil, locator: ColimaPathLocator? = nil,
                probe: @escaping HostProbe = SystemAdapter.liveProbe) {
        let settingsSuite = settingsSuite ?? PrivateRun.settingsSuite(environment.variables)
        let loginItem = loginItem ?? PrivateRun.loginItem(environment.variables, home: environment.home)
        self.environment = environment
        self.settings = SettingsStore(suiteName: settingsSuite)
        self.loginItem = loginItem
        self.locator = locator ?? ColimaPathLocator(environment: environment)
        self.probe = probe
    }

    // MARK: colima and host

    public func colimaPath() async -> String? {
        locator.findColima(chosen: settings.load().colimaPath)
    }

    public func hostResources() async throws -> HostResources {
        try probe(environment.home)
    }

    /// CPU count, physical memory and the free space of the volume of the home folder.
    public static let liveProbe: HostProbe = { home in
        let info = ProcessInfo.processInfo
        let values = try? URL(fileURLWithPath: home).resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        let free = values?.volumeAvailableCapacityForImportantUsage ?? 0
        return HostResources(cpuCount: info.activeProcessorCount, memoryBytes: Int64(info.physicalMemory), diskFreeBytes: free)
    }

    // MARK: contexts

    public func dockerContexts() async throws -> [DeskContext] { try DockerContexts(environment: environment).list() }
    public func useDockerContext(_ name: String) async throws { try DockerContexts(environment: environment).use(name) }
    public func kubeContexts() async throws -> [DeskContext] { KubeConfigFiles(environment: environment).list() }
    public func useKubeContext(_ name: String) async throws { try KubeConfigFiles(environment: environment).use(name) }

    // MARK: settings and launch at login

    public func loadSettings() async throws -> DeskSettings {
        var loaded = settings.load()
        loaded.launchAtLogin = await loginItem.status() == .enabled
        return loaded
    }

    public func saveSettings(_ new: DeskSettings) async throws {
        try settings.save(new)
        // Launch at login lives in the system, not in the stored value.
        let enabled = await loginItem.status() == .enabled
        if enabled != new.launchAtLogin { try await setLaunchAtLogin(new.launchAtLogin) }
    }

    public func dockerChoice() async -> String? { settings.dockerChoice() }
    public func setDockerChoice(_ name: String?) async { settings.setDockerChoice(name) }

    /// Writes the chosen machine's Docker context back as Colima writes it (T7: Colima's stop removes it, docker would then fall back to
    /// /var/run/docker.sock) and makes it current, so docker commands wait for the machine instead of reaching another engine.
    public func restoreColimaContext(_ profile: String) async throws {
        let socket = URL(filePath: ColimaConfigFile.stateFolder(environment: environment.variables)).appending(path: profile).appending(path: "docker.sock").path
        let contexts = DockerContexts(environment: environment)
        let name = DockerContextNaming.contextName(of: profile)
        // `docker context create <name> --description <…> --docker host=unix://<COLIMA_HOME>/<profile>/docker.sock` when missing, then
        // `docker context use <name>` (the pilot's steps on the real Colima; Colima's next start keeps an existing context, context.go:21).
        if try !contexts.list().contains(where: { $0.name == name }) {
            try contexts.create(name, endpoint: "unix://" + socket, description: ColimaContextWords.description(profile: profile))
        }
        try contexts.use(name)
    }

    public func launchAtLogin() async throws -> Bool { await loginItem.status() == .enabled }

    public func setLaunchAtLogin(_ on: Bool) async throws {
        do { try await loginItem.setEnabled(on) }
        catch {
            throw DeskError(.permissionDenied, "Cannot change launch at login", recovery: "Allow Colima Desk in System Settings, General, Login Items")
        }
    }
}
