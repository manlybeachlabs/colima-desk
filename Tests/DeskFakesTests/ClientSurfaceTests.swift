import DeskFakes
import DeskKit
import Foundation
import Testing

/// The surface test of every client: in `busy-20` the fake world answers every endpoint; in `error` every endpoint throws a DeskError.
/// A new endpoint gets a line in `everyCall` (the list is the contract the GUI and backend tracks share).

private let machine = "default"
private let container = "shop-web-1"

private func first<S: AsyncSequence & Sendable>(_ sequence: S) async throws -> S.Element? where S.Element: Sendable {
    var iterator = sequence.makeAsyncIterator()
    return try await iterator.next()
}

/// Every endpoint of every client, as (name, call).
private func everyCall(_ c: DeskClients) -> [(String, @Sendable () async throws -> Void)] {
    [
        ("machines.list", { () async throws in #expect(try await c.machines.list().count == 2) }),
        ("machines.details", { _ = try await c.machines.details(name: machine) }),
        ("machines.config", { _ = try await c.machines.config(name: machine) }),
        ("machines.start", { try await c.machines.start(name: machine) }),
        ("machines.usage", { _ = try await c.machines.usage(name: machine) }),
        ("machines.version", { () async throws in #expect(try await c.machines.version() == "0.10.3") }),
        ("machines.engineInfo", { _ = try await c.machines.engineInfo(name: machine) }),
        ("machines.diskUsage", { _ = try await c.machines.diskUsage(name: machine) }),
        ("containers.list", { () async throws in #expect(try await c.containers.list(machine: machine).count == 20) }),
        ("containers.inspect", { _ = try await c.containers.inspect(machine: machine, id: container) }),
        ("containers.logs", { () async throws in #expect(try await first(c.containers.logs(machine: machine, id: container, options: LogOptions(tail: 5, follow: false))) != nil) }),
        ("containers.stop", { try await c.containers.stop(machine: machine, id: "dev-ubuntu") }),
        ("containers.start", { try await c.containers.start(machine: machine, id: "dev-ubuntu") }),
        ("containers.restart", { try await c.containers.restart(machine: machine, id: "dev-ubuntu") }),
        ("containers.kill", { try await c.containers.kill(machine: machine, id: "dev-ubuntu") }),
        ("containers.remove", { try await c.containers.remove(machine: machine, id: "temp-alpine", force: false) }),
        ("exec.container", {
            let session = try await c.exec.container(machine: machine, id: container, command: ["/bin/sh"], size: TerminalSize())
            #expect(try await first(session.output) != nil)
            await session.close()
        }),
        ("exec.machine", {
            let session = try await c.exec.machine(name: machine, size: TerminalSize())
            try await session.write(Array("exit\r".utf8))
            #expect(await session.exitCode() == 0)
        }),
        ("stats.container", { () async throws in #expect(try await first(c.stats.container(machine: machine, id: container)) != nil) }),
        ("stats.all", { () async throws in #expect(try await first(c.stats.all(machine: machine))?.isEmpty == false) }),
        ("stats.machine", { () async throws in #expect(try await first(c.stats.machine(name: machine)) != nil) }),
        ("archive.list", { () async throws in #expect(try await c.archive.list(machine: machine, id: container, path: "/").isEmpty == false) }),
        ("archive.read", { () async throws in #expect(try await c.archive.read(machine: machine, id: container, path: "/etc/hostname", maxBytes: 100).isEmpty == false) }),
        ("images.list", { () async throws in #expect(try await c.images.list(machine: machine).count == 12) }),
        ("images.pull", { () async throws in #expect(try await first(c.images.pull(machine: machine, reference: "busybox")) != nil) }),
        ("images.prune", { _ = try await c.images.prune(machine: machine, all: false) }),
        ("images.remove", { try await c.images.remove(machine: machine, id: "ubuntu:24.04", force: true) }),
        ("volumes.list", { () async throws in #expect(try await c.volumes.list(machine: machine).count == 6) }),
        ("volumes.create", { _ = try await c.volumes.create(machine: machine, name: "fresh") }),
        ("volumes.remove", { try await c.volumes.remove(machine: machine, name: "fresh", force: false) }),
        ("volumes.prune", { _ = try await c.volumes.prune(machine: machine) }),
        ("networks.list", { () async throws in #expect(try await c.networks.list(machine: machine).count == 4) }),
        ("networks.create", { _ = try await c.networks.create(machine: machine, name: "fresh", driver: "bridge") }),
        ("networks.remove", { try await c.networks.remove(machine: machine, id: "fresh") }),
        ("networks.prune", { _ = try await c.networks.prune(machine: machine) }),
        ("context.dockerContexts", { () async throws in #expect(try await c.context.dockerContexts().isEmpty == false) }),
        ("context.useDocker", { try await c.context.useDocker(name: "colima") }),
        ("context.kubeContexts", { _ = try await c.context.kubeContexts() }),
        ("settings.load", { _ = try await c.settings.load() }),
        ("settings.save", { try await c.settings.save(settings: DeskSettings(confirmDeletes: false)) }),
        ("settings.launchAtLogin", { _ = try await c.settings.launchAtLogin() }),
        ("settings.setLaunchAtLogin", { try await c.settings.setLaunchAtLogin(on: true) }),
        ("system.colimaPath", { () async throws in #expect(try await c.system.colimaPath() != nil) }),
        ("system.hostResources", { _ = try await c.system.hostResources() }),
        ("kube.portForwards", { _ = try await c.kube.portForwards() }),
        ("machines.stop", { try await c.machines.stop(name: "default") }),
        ("machines.restart", { try await c.machines.restart(name: "work") }),
        ("machines.create", { try await c.machines.create(config: MachineConfig(name: "fresh")) }),
        ("machines.edit", { try await c.machines.edit(config: MachineConfig(name: "fresh", cpus: 3)) }),
        ("machines.delete", { try await c.machines.delete(name: "fresh", withData: true) }),
    ]
}

private func kubeCalls(_ c: DeskClients) -> [(String, @Sendable () async throws -> Void)] {
    [
        ("kube.namespaces", { () async throws in #expect(try await c.kube.namespaces(machine: machine) == ["default", "kube-system"]) }),
        ("kube.pods", { () async throws in #expect(try await c.kube.pods(machine: machine, namespace: nil).count == 10) }),
        ("kube.services", { () async throws in #expect(try await c.kube.services(machine: machine, namespace: "default").count == 4) }),
        ("kube.logs", { () async throws in #expect(try await first(c.kube.logs(machine: machine, namespace: "default", pod: "redis-0", container: nil)) != nil) }),
        ("kube.portForward", {
            let forward = try await c.kube.portForward(machine: machine, namespace: "default", service: "web", remotePort: 80, localPort: nil)
            #expect(try await c.kube.portForwards() == [forward])
            try await c.kube.stopPortForward(id: forward.id)
        }),
        ("kube.delete", { try await c.kube.delete(machine: machine, kind: .pod, namespace: "default", name: "redis-0") }),
        ("context.useKube", { try await c.context.useKube(name: "colima") }),
    ]
}

@Suite struct ClientSurfaceTests {
    @Test func busy20AnswersEveryCall() async throws {
        let world = World(scenario: .busy20, delay: .zero, tick: .milliseconds(1))
        for (name, call) in everyCall(world.clients) {
            do { try await call() } catch { Issue.record("\(name) threw \(error)") }
        }
        let operations = await world.clients.operations.current()
        #expect(operations.contains { $0.kind == .pull && $0.state == .succeeded })
    }

    @Test func k8sOnAnswersKubeCalls() async throws {
        let world = World(scenario: .k8sOn, delay: .zero, tick: .milliseconds(1))
        for (name, call) in kubeCalls(world.clients) {
            do { try await call() } catch { Issue.record("\(name) threw \(error)") }
        }
    }

    @Test func errorScenarioThrowsEverywhere() async throws {
        let world = World(scenario: .error, delay: .zero, tick: .milliseconds(1))
        for (name, call) in everyCall(world.clients) + kubeCalls(world.clients) {
            do {
                try await call()
                if !name.hasPrefix("exec.machine") { Issue.record("\(name) did not throw in scenario error") }
            } catch {
                #expect(error is DeskError, "\(name) threw \(error), not a DeskError")
            }
        }
    }

    @Test func everyScenarioBuilds() async throws {
        for scenario in Scenario.allCases {
            let world = World(scenario: scenario, delay: .zero)
            let machines = try? await world.clients.machines.list()
            switch scenario {
            case .empty: #expect(machines == [])
            case .noColima, .error: #expect(machines == nil)
            case .allStopped: #expect(machines?.allSatisfy { $0.status == .stopped } == true)
            case .busy20: #expect(machines?.count == 2)
            case .compose3:
                let containers = try await world.clients.containers.list(machine: "default")
                #expect(ComposeProject.group(containers).projects.count == 3)
            case .k8sOn: #expect(machines?.first?.kubernetes == true)
            case .twoRunning: #expect(machines?.count == 2 && machines?.allSatisfy { $0.status == .running } == true)
            case .busy200: #expect(try await world.clients.containers.list(machine: "default").count == 200)
            }
        }
    }
}
