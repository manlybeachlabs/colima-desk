import ComposableArchitecture
import ConcurrencyExtras
import DeskKit
import Foundation
import Testing
import CastleDesign
import DeskFakes
@testable import FeatureContainers

/// containers-new S01 to S12: the New Container sheet's reducer (validation, request body, Create vs Create & Start, 409, pull, start failure).
@MainActor
@Suite struct NewContainerTests {
    nonisolated static func id(_ n: Int) -> UUID { UUID(uuidString: String(format: "00000000-0000-0000-0000-%012d", n))! }

    func makeStore(_ state: NewContainerFeature.State = NewContainerFeature.State(machine: "default"),
                   _ deps: @escaping (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<NewContainerFeature> {
        TestStore(initialState: state) { NewContainerFeature() } withDependencies: {
            $0.uuid = .incrementing
            $0.continuousClock = ImmediateClock()
            $0.containersClient.exposedPorts = { _, _ in [] }
            deps(&$0)
        }
    }

    nonisolated static func stream(_ steps: [ContainerCreateStep], error: DeskError? = nil) -> AsyncThrowingStream<ContainerCreateStep, any Error> {
        AsyncThrowingStream { continuation in
            for step in steps { continuation.yield(step) }
            continuation.finish(throwing: error)
        }
    }

    @Test func S01_createIsOffUntilTheImagePasses() {
        var state = NewContainerFeature.State(machine: "default")
        #expect(!state.canCreate)
        state.image = "Nginx Latest"
        #expect(state.imageProblem == "An image name has no spaces")
        #expect(!state.canCreate)
        state.image = "nginx:1.27"
        #expect(state.canCreate)
        state.name = "x"
        #expect(!state.canCreate && state.nameProblem != nil)
        state.name = "web"
        state.workingDir = "srv"
        #expect(!state.canCreate && state.workingDirProblem == "The working directory starts with /")
    }

    @Test func S02_filledFormBuildsTheSpec() {
        var state = NewContainerFeature.State(machine: "default", image: " nginx:1.27 ")
        state.platformIndex = 2
        state.name = "web"
        state.restartIndex = 2
        state.ports = [.init(id: Self.id(1), host: "8080", container: "80")]
        state.env = [.init(id: Self.id(2), key: "A", value: "1"), .init(id: Self.id(3))]
        state.volumes = [.init(id: Self.id(4), source: "web-data", target: "/data")]
        state.command = #"nginx -g "daemon off;""#
        state.entrypoint = "/docker-entrypoint.sh"
        state.workingDir = "/srv"
        state.privileged = true
        #expect(state.spec == ContainerCreateSpec(
            image: "nginx:1.27", platform: "linux/amd64", name: "web", autoRemove: false, restartPolicy: "unless-stopped",
            ports: [.init(hostPort: 8080, containerPort: 80)], env: ["A=1"], binds: [.init(source: "web-data", target: "/data")],
            cmd: ["nginx", "-g", "daemon off;"], entrypoint: ["/docker-entrypoint.sh"], workingDir: "/srv", privileged: true))
    }

    @Test func S03_removeAfterStopTurnsRestartPolicyOff() async {
        let store = makeStore(.init(machine: "default", image: "alpine"))
        await store.send(.restartSelected(1)) { $0.restartIndex = 1 }
        #expect(store.state.restartPolicy == "always" && store.state.restartEnabled)
        await store.send(.autoRemoveChanged(true)) { $0.autoRemove = true }
        #expect(store.state.restartPolicy == "no" && !store.state.restartEnabled)
        #expect(store.state.spec.restartPolicy == "no" && store.state.spec.autoRemove)
    }

    @Test func S04_createAndStartSendsTheSpecThenStarts() async {
        let sent = LockIsolated<ContainerCreateSpec?>(nil)
        let started = LockIsolated<[String]>([])
        let store = makeStore(.init(machine: "default", image: "nginx:1.27")) {
            $0.containersClient.create = { _, spec in sent.setValue(spec); return Self.stream([.creating, .created(id: "c1")]) }
            $0.containersClient.start = { _, id in started.withValue { $0.append(id) } }
        }
        await store.send(.nameChanged("web")) { $0.name = "web" }
        await store.send(.createAndStartTapped) { $0.phase = .creating }
        await store.receive(\.createStep)
        await store.receive(\.createStep) { $0.phase = .starting(containerID: "c1") }
        await store.receive(\.startFinished) { $0.phase = .editing }
        await store.receive(\.delegate, .finished(containerID: "c1", started: true))
        #expect(sent.value?.name == "web" && sent.value?.image == "nginx:1.27")
        #expect(started.value == ["c1"])
    }

    @Test func S05_createDoesNotStart() async {
        let store = makeStore(.init(machine: "default", image: "nginx:1.27")) {
            $0.containersClient.create = { _, _ in Self.stream([.creating, .created(id: "c1")]) }
        }
        await store.send(.createTapped) { $0.phase = .creating; $0.startsAfterCreate = false }
        await store.receive(\.createStep)
        await store.receive(\.createStep) { $0.phase = .editing }
        await store.receive(\.delegate, .finished(containerID: "c1", started: false))
    }

    @Test func S06_takenNameShowsUnderName() async {
        let store = makeStore(.init(machine: "default", image: "nginx")) {
            $0.containersClient.create = { _, _ in Self.stream([.creating], error: DeskError(.inUse, "A container named web already exists")) }
        }
        await store.send(.nameChanged("web")) { $0.name = "web" }
        await store.send(.createAndStartTapped) { $0.phase = .creating }
        await store.receive(\.createStep)
        await store.receive(\.createFailed) {
            $0.phase = .editing
            $0.nameTaken = "A container named web already exists on default."
        }
        #expect(!store.state.canCreate)
        await store.send(.nameChanged("web2")) { $0.name = "web2"; $0.nameTaken = nil }
        #expect(store.state.canCreate)
    }

    @Test func S07_missingImagePullsWithBytesThenCreates() async {
        let store = makeStore(.init(machine: "default", image: "postgres:17")) {
            $0.containersClient.create = { _, _ in
                Self.stream([.pulling(PullProgress(status: "Pulling from library/postgres")),
                             .pulling(PullProgress(layer: "a", status: "Downloading", currentBytes: 34_000_000, totalBytes: 100_000_000)),
                             .pulling(PullProgress(layer: "b", status: "Downloading", currentBytes: 0, totalBytes: 20_000_000)),
                             .creating, .created(id: "c9")])
            }
        }
        await store.send(.createTapped) { $0.phase = .creating; $0.startsAfterCreate = false }
        await store.receive(\.createStep) { $0.phase = .pulling(current: 0, total: 0) }
        #expect(store.state.stepText == "Pulling postgres:17")
        await store.receive(\.createStep) {
            $0.layers = ["a": .init(current: 34_000_000, total: 100_000_000)]
            $0.phase = .pulling(current: 34_000_000, total: 100_000_000)
        }
        await store.receive(\.createStep) {
            $0.layers["b"] = .init(current: 0, total: 20_000_000)
            $0.phase = .pulling(current: 34_000_000, total: 120_000_000)
        }
        #expect(store.state.stepText == "Pulling postgres:17 · 34 of 120 MB")
        await store.receive(\.createStep) { $0.phase = .creating }
        #expect(store.state.stepText == "Creating…")
        await store.receive(\.createStep) { $0.phase = .editing }
        await store.receive(\.delegate, .finished(containerID: "c9", started: false))
    }

    @Test func S08_startFailureKeepsTheSheetThenTryAgain() async {
        let attempts = LockIsolated(0)
        let store = makeStore(.init(machine: "default", image: "nginx")) {
            $0.containersClient.create = { _, _ in Self.stream([.created(id: "c1")]) }
            $0.containersClient.start = { _, _ in
                attempts.withValue { $0 += 1 }
                if attempts.value == 1 { throw DeskError(.commandFailed, "port is already allocated") }
            }
        }
        await store.send(.nameChanged("web")) { $0.name = "web" }
        await store.send(.createAndStartTapped) { $0.phase = .creating }
        await store.receive(\.createStep) { $0.phase = .starting(containerID: "c1") }
        await store.receive(\.startFinished) { $0.phase = .startFailed(containerID: "c1", message: "port is already allocated") }
        #expect(NewContainerText.startFailed(store.state.displayName, message: "port is already allocated") == "Created web, but it couldn't start: port is already allocated")
        await store.send(.tryAgainTapped) { $0.phase = .starting(containerID: "c1") }
        await store.receive(\.startFinished) { $0.phase = .editing }
        await store.receive(\.delegate, .finished(containerID: "c1", started: true))
    }

    @Test func S09_closeAfterStartFailureKeepsTheContainer() async {
        var state = NewContainerFeature.State(machine: "default", image: "nginx")
        state.phase = .startFailed(containerID: "c1", message: "boom")
        let store = makeStore(state)
        await store.send(.closeTapped) { $0.phase = .editing }
        await store.receive(\.delegate, .finished(containerID: "c1", started: false))
    }

    @Test func S10_imageFillsPortsUntilEdited() async {
        let store = makeStore {
            $0.containersClient.exposedPorts = { _, image in image == "nginx" ? [.init(hostPort: 80, containerPort: 80)] : [.init(hostPort: 5432, containerPort: 5432)] }
        }
        await store.send(.imageChanged("nginx")) { $0.image = "nginx" }
        await store.receive(\.exposedPortsLoaded) { $0.ports = [.init(id: Self.id(0), host: "80", container: "80")] }
        await store.send(.portHostChanged(Self.id(0), "8080")) { $0.ports[0].host = "8080"; $0.portsEdited = true }
        await store.send(.imageChanged("postgres")) { $0.image = "postgres" }
        await store.receive(\.exposedPortsLoaded)   // edited by hand: kept
        #expect(store.state.ports.map(\.host) == ["8080"])
    }

    /// Owner review 5 (T7): typing the image never asks Docker Hub; the field takes what is typed (no suggestion list, no search).
    @Test func S16_typingTheImageNeverSearchesDockerHub() async {
        let searched = LockIsolated(0)
        let store = makeStore {
            $0.imagesClient.search = { _, _ in searched.withValue { $0 += 1 }; return [HubImage(name: "nginxinc/nginx-unprivileged")] }
        }
        await store.send(.imageChanged("ngi")) { $0.image = "ngi" }
        await store.receive(\.exposedPortsLoaded)
        await store.send(.imageChanged("nginx")) { $0.image = "nginx" }
        await store.receive(\.exposedPortsLoaded)
        #expect(searched.value == 0)
        #expect(store.state.spec.image == "nginx")
    }

    @Test func S11_pasteOfEnvLinesSplits() async {
        let store = makeStore(.init(machine: "default", image: "postgres"))
        await store.send(.addVariableTapped) { $0.env = [.init(id: Self.id(0))] }
        await store.send(.envKeyChanged(Self.id(0), "POSTGRES_USER=app\nexport POSTGRES_PASSWORD=s3cret\n# comment\n")) {
            $0.env = [.init(id: Self.id(1), key: "POSTGRES_USER", value: "app"), .init(id: Self.id(2), key: "POSTGRES_PASSWORD", value: "s3cret")]
        }
        await store.send(.addPortTapped) { $0.ports = [.init(id: Self.id(3))]; $0.portsEdited = true }
        #expect(!store.state.canCreate)   // an empty port row is wrong
        await store.send(.removePortTapped(Self.id(3))) { $0.ports = [] }
        #expect(store.state.canCreate)
    }

    @Test func S12_cancelStopsAPullAndKeepsTheSheet() async {
        let store = makeStore(.init(machine: "default", image: "postgres:17")) {
            $0.containersClient.create = { _, _ in
                AsyncThrowingStream { continuation in
                    continuation.yield(.pulling(PullProgress(layer: "a", status: "Downloading", currentBytes: 1, totalBytes: 10)))
                }
            }
        }
        await store.send(.createTapped) { $0.phase = .creating; $0.startsAfterCreate = false }
        await store.receive(\.createStep) {
            $0.layers = ["a": .init(current: 1, total: 10)]
            $0.phase = .pulling(current: 1, total: 10)
        }
        await store.send(.cancelTapped) { $0.phase = .editing; $0.layers = [:] }
    }

    @Test func S13_wordsAndShellSplit() {
        #expect(NewContainerText.message(machine: "default") == "Runs on the Colima machine default.")
        #expect(NewContainerText.toast("web", started: true) == "Started web")
        #expect(NewContainerText.toast("web", started: false) == "Created web")
        #expect(NewContainerText.shellSplit(#"sh -c 'echo "hi there"' a\ b"#) == ["sh", "-c", #"echo "hi there""#, "a b"])
        #expect(NewContainerText.shellSplit("  ") == [])
        #expect(NewContainerText.envLines("A=1") == nil)
    }

    @Test func S14_stoppedMachineOffersStartInPlace() async {
        @Shared(.engineState) var engine
        $engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        let started = LockIsolated<[String]>([])
        let store = makeStore(NewContainerFeature.State(machine: "default", image: "nginx")) {
            $0.machinesClient.start = { name in started.withValue { $0.append(name) } }
        }
        #expect(store.state.engineOff == .stopped(machine: "default", otherRunning: nil))
        await store.send(.startMachineTapped)
        await store.finish()
        #expect(started.value == ["default"])
        $engine.withLock { $0 = .running(machine: "default") }
        #expect(store.state.engineOff == nil)
        var other = NewContainerFeature.State(machine: "work")
        $engine.withLock { $0 = .stopped(machine: "default", otherRunning: "work") }
        #expect(other.engineOff == nil)   // the state is about another machine
        other.name = ""
    }

    @Test func S15_inProcessWorldCreatesFromTheSheet() async throws {
        let world = World(scenario: .busy20, delay: .zero, tick: .zero)
        let client = world.clients.containers
        let store = makeStore(NewContainerFeature.State(machine: "default", image: "httpd:2.4")) { $0.containersClient = client }
        store.exhaustivity = .off
        await store.send(.nameChanged("site"))
        await store.send(.createAndStartTapped)
        await store.receive(\.delegate, timeout: .seconds(5))
        let made = try await client.list("default").first { $0.name == "site" }
        #expect(made?.image == "httpd:2.4" && made?.state == .running)
        #expect(try await client.exposedPorts("default", "nginx:1.27") == [.init(hostPort: 80, containerPort: 80)])
    }
}
