import DeskKit
import Foundation
import Testing

/// migrate-S03: the plan of Migrate from Docker Desktop: what is copied, in which order, what is skipped and why, and the warnings.
struct MigrationPlanTests {
    static let inventory = MigrationInventory(
        images: [MigrationImage(id: "sha256:a1", tags: ["nginx:1.27"], size: 192 << 20), MigrationImage(id: "sha256:a3", tags: ["acme/store-api:1.4", "acme/store-api:latest"], size: 96 << 20),
                 MigrationImage(id: "sha256:a4", tags: ["alpine:3.20"], size: 8 << 20)],
        volumes: [MigrationVolume(name: "uploads", size: 3 << 20), MigrationVolume(name: "store_db-data", size: 54 << 20)],
        containers: [MigrationContainer(id: "c3", name: "scratchpad", image: "alpine:3.20", bindPaths: ["/Users/Shared/scratch"]),
                     MigrationContainer(id: "c2", name: "store-db-1", image: "postgres:16", project: "store"),
                     MigrationContainer(id: "c1", name: "store-web-1", image: "nginx:1.27", project: "store")])

    @Test func CASE_MIG_03_planOrderSkipsAndWarnings() {
        let target = MigrationTargetNames(imageTags: ["nginx:1.27", "acme/store-api:1.4"], volumes: ["uploads"], containers: ["store-web-1"])
        let plan = MigrationPlan.make(Self.inventory, target: target, kinds: Set(MigrationKind.allCases))
        // Images smallest first; an image with one tag missing on the machine still travels.
        #expect(plan.items.map(\.id) == ["images/alpine:3.20", "images/acme/store-api:1.4", "volumes/store_db-data", "containers/store-db-1", "containers/scratchpad"])
        #expect(plan.skipped.map(\.id) == ["images/nginx:1.27", "volumes/uploads", "containers/store-web-1"])
        #expect(plan.warnings == ["scratchpad uses the folder /Users/Shared/scratch of your Mac. It works on Colima only when that folder is shared with the machine."])
        #expect(plan.count(.images) == 2)
        #expect(plan.bytes(.images) == (96 << 20) + (8 << 20))
        #expect(plan.totalBytes == (96 << 20) + (8 << 20) + (54 << 20))
    }

    @Test func CASE_MIG_03_kindsChosen() {
        let plan = MigrationPlan.make(Self.inventory, target: MigrationTargetNames(), kinds: [.volumes])
        #expect(plan.items.map(\.kind) == [.volumes, .volumes])
        #expect(plan.skipped.isEmpty)
        #expect(MigrationPlan.make(Self.inventory, target: MigrationTargetNames(), kinds: []).items.isEmpty)
    }

    /// migrate-S01: Docker Desktop is found by its context; its socket from the endpoint.
    @Test func CASE_MIG_01_contextAndSocket() {
        let contexts = [DeskContext(name: "default", endpoint: "unix:///var/run/docker.sock"), DeskContext(name: "desktop-linux", endpoint: "unix:///Users/me/.docker/run/docker.sock")]
        #expect(DockerDesktop.context(in: contexts)?.name == "desktop-linux")
        #expect(DockerDesktop.socketPath(endpoint: "unix:///Users/me/.docker/run/docker.sock") == "/Users/me/.docker/run/docker.sock")
        #expect(DockerDesktop.socketPath(endpoint: "tcp://127.0.0.1:2375") == nil)
        #expect(DockerDesktop.context(in: [contexts[0]]) == nil)
        #expect(DockerDesktop.Status.notRunning(socket: "/s").socket == "/s")
    }
}
