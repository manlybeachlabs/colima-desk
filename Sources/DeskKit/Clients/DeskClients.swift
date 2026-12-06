import Dependencies

/// The list of every backend client, so the root, the fake world and the tests can say "all of them" in one place.
/// A new client is added here, to `World.install(into:)` in DeskFakes and to the root's live wiring.
public struct DeskClients: Sendable {
    public var machines: MachinesClient
    public var containers: ContainersClient
    public var exec: ExecClient
    public var stats: StatsClient
    public var archive: ArchiveClient
    public var images: ImagesClient
    public var volumes: VolumesClient
    public var networks: NetworksClient
    public var kube: KubeClient
    public var context: ContextClient
    public var settings: SettingsClient
    public var system: SystemClient
    public var operations: OperationsClient
    /// The engines a new machine may use, and Install Krunkit (D-039). Defaults to not checked (Apple Virtualization).
    public var engine: EngineClient
    /// File > Migrate from Docker Desktop… (D-042). Defaults to finding no Docker Desktop (the in-memory world has none).
    public var migration: MigrationClient

    public init(machines: MachinesClient, containers: ContainersClient, exec: ExecClient, stats: StatsClient, archive: ArchiveClient, images: ImagesClient,
                volumes: VolumesClient, networks: NetworksClient, kube: KubeClient, context: ContextClient, settings: SettingsClient, system: SystemClient,
                operations: OperationsClient, engine: EngineClient = .constant(.notChecked),
                migration: MigrationClient = MigrationClient()) {
        self.machines = machines
        self.containers = containers
        self.exec = exec
        self.stats = stats
        self.archive = archive
        self.images = images
        self.volumes = volumes
        self.networks = networks
        self.kube = kube
        self.context = context
        self.settings = settings
        self.system = system
        self.operations = operations
        self.engine = engine
        self.migration = migration
    }

    /// Sets every client in a dependency context: `withDependencies { clients.install(into: &$0) }`.
    public func install(into values: inout DependencyValues) {
        values.machinesClient = machines
        values.containersClient = containers
        values.execClient = exec
        values.statsClient = stats
        values.archiveClient = archive
        values.imagesClient = images
        values.volumesClient = volumes
        values.networksClient = networks
        values.kubeClient = kube
        values.contextClient = context
        values.settingsClient = settings
        values.systemClient = system
        values.operationsClient = operations
        values.engineClient = engine
        values.migrationClient = migration
    }

    /// Makes these clients the preview values of every client type.
    public func installAsPreview() {
        PreviewWorld.install(machines)
        PreviewWorld.install(containers)
        PreviewWorld.install(exec)
        PreviewWorld.install(stats)
        PreviewWorld.install(archive)
        PreviewWorld.install(images)
        PreviewWorld.install(volumes)
        PreviewWorld.install(networks)
        PreviewWorld.install(kube)
        PreviewWorld.install(context)
        PreviewWorld.install(settings)
        PreviewWorld.install(system)
        PreviewWorld.install(operations)
        PreviewWorld.install(engine)
        PreviewWorld.install(migration)
    }
}
