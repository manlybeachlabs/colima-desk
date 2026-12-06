import CastleDesign
import ComposableArchitecture
import DeskFakes
import DeskFiles
import DeskKit
import Foundation
import Testing
@testable import FeatureImages

private let t0 = Date(timeIntervalSince1970: 1_764_579_600)

private func img(_ n: Int, _ tag: String?, mb: Int64, containers: Int = 0, days: Double = 1) -> ContainerImage {
    ContainerImage(id: "sha256:" + String(format: "%064x", n), tags: tag.map { [$0] } ?? [], sizeBytes: mb << 20, created: t0.addingTimeInterval(-days * 86_400), containers: containers)
}

private let sample = [
    img(1, "nginx:1.27", mb: 192, containers: 2, days: 3),
    img(2, "redis:7", mb: 117, days: 12),
    img(3, "postgres:16", mb: 438, containers: 1, days: 9),
    img(4, nil, mb: 88, days: 40),
]

@MainActor
private func loadedStore(_ images: [ContainerImage] = sample, configure: (inout ImagesFeature.State) -> Void = { _ in },
                         deps: (inout DependencyValues) -> Void = { _ in }) -> TestStoreOf<ImagesFeature> {
    var state = ImagesFeature.State()
    state.$machine.withLock { $0 = "default" }
    state.images = images
    state.phase = .loaded
    state.loadedMachine = "default"
    configure(&state)
    return TestStore(initialState: state) { ImagesFeature() } withDependencies: {
        $0.continuousClock = ImmediateClock()
        $0.date.now = t0
        deps(&$0)
    }
}

@MainActor
@Suite struct ImagesTests {
    @Test func CASE_IMAGES_01_list_shows_rows() async {
        let store = loadedStore()
        #expect(store.state.rows.count == 4)
        #expect(store.state.subtitle.hasPrefix("4 images · "))
        let nginx = store.state.rows.first { $0.repository == "nginx" }
        #expect(nginx?.tag == "1.27")
        #expect(ImagesFormat.inUse(nginx?.image.containers ?? 0) == "2 containers")
        #expect(ImagesFormat.created(nginx!.image.created, now: t0) == "3 days ago")

        // The list is fetched on appear.
        var state = ImagesFeature.State()
        state.$machine.withLock { $0 = "default" }
        let fresh = TestStore(initialState: state) { ImagesFeature() } withDependencies: {
            $0.imagesClient.list = { machine in #expect(machine == "default"); return sample }
            $0.date.now = t0
        }
        fresh.exhaustivity = .off
        await fresh.send(.onAppear) { $0.phase = .loading; $0.loadedMachine = "default" }
        await fresh.receive(\.loaded) { $0.phase = .loaded; $0.images = sample; $0.now = t0 }
        await fresh.skipInFlightEffects()
    }

    @Test func CASE_IMAGES_02_dangling_row() async {
        let store = loadedStore()
        let row = store.state.rows.first { $0.reference == nil }
        #expect(row?.repository == "<none>")
        #expect(row?.tag == "<none>")
        #expect(row?.displayName == row?.image.shortID)
    }

    @Test func CASE_IMAGES_03_loading_state() async {
        var state = ImagesFeature.State()
        state.$machine.withLock { $0 = "default" }
        let store = TestStore(initialState: state) { ImagesFeature() } withDependencies: {
            $0.imagesClient.list = { _ in try await Task.sleep(for: .seconds(60)); return [] }
        }
        store.exhaustivity = .off
        await store.send(.onAppear) { $0.phase = .loading }
        #expect(store.state.subtitle == "Loading")
        await store.skipInFlightEffects()
    }

    @Test func CASE_IMAGES_04_empty_state() async {
        let store = loadedStore([])
        #expect(store.state.subtitle == "No images")
        #expect(store.state.rows.isEmpty)
        await store.send(.pullTapped) { $0.pull = PullFeature.State(machine: "default") }
    }

    @Test func CASE_IMAGES_05_error_and_retry() async {
        var state = ImagesFeature.State()
        state.$machine.withLock { $0 = "work" }
        state.phase = .failed(.machineNotRunning("work"))
        state.loadedMachine = "work"
        let calls = LockIsolated(0)
        let store = TestStore(initialState: state) { ImagesFeature() } withDependencies: {
            $0.date.now = t0
            $0.imagesClient.list = { _ in
                calls.withValue { $0 += 1 }
                if calls.value == 1 { throw DeskError(.commandFailed, "Docker is not answering", recovery: "Check the machine") }
                return sample
            }
        }
        await store.send(.refreshTapped) { $0.phase = .loading }
        await store.receive(\.loaded) { $0.phase = .failed(DeskError(.commandFailed, "Docker is not answering", recovery: "Check the machine")); $0.now = t0 }
        await store.send(.refreshTapped) { $0.phase = .loading }
        await store.receive(\.loaded) { $0.phase = .loaded; $0.images = sample }
        #expect(store.state.subtitle.hasPrefix("4 images"))
    }

    @Test func CASE_IMAGES_21_no_machine_or_stopped_machine_shows_the_shared_empty_state() async {
        // images-S19: no machine, or one known to be off, asks Docker nothing: the engine-off state speaks (the same on every page), no error screen.
        var state = ImagesFeature.State()
        state.$machine.withLock { $0 = nil }
        let none = TestStore(initialState: state) { ImagesFeature() } withDependencies: { $0.date.now = t0 }
        await none.send(.refreshTapped)
        #expect(none.state.phase == .idle)

        let calls = LockIsolated(0)
        let stopped = loadedStore(deps: { $0.imagesClient.list = { _ in calls.withValue { $0 += 1 }; return sample } })
        stopped.state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        await stopped.send(.refreshTapped)
        await stopped.send(.eventsReloadDue)
        #expect(calls.value == 0)
        #expect(stopped.state.engine.offKind == .stopped(machine: "default", otherRunning: nil))
        // The machine starts under the page: the list reads again quietly (the list shown stays, no Loading in between).
        stopped.state.$engine.withLock { $0 = .running(machine: "default") }
        await stopped.send(.engineChanged)
        await stopped.receive(\.loaded) { $0.now = t0 }
        #expect(calls.value == 1)
    }

    @Test func CASE_IMAGES_29_run_opens_new_container_with_the_image() async {
        // "Run…" on an image row or in its detail opens the New Container sheet on the Containers page with the image (T11).
        let opened = LockIsolated<[NavigationRequest]>([])
        let store = loadedStore(deps: { $0.navigator.open = { request in opened.withValue { $0.append(request) } } })
        await store.send(.runTapped("alpine:latest"))
        await store.finish()
        #expect(opened.value == [NavigationRequest(page: .containers, selection: "new?image=alpine:latest")])
    }

    @Test func CASE_IMAGES_30_start_in_place() async {
        // The stopped machine's Start button starts it from the Images page.
        let started = LockIsolated<[String]>([])
        let store = loadedStore(deps: { $0.machinesClient.start = { name in started.withValue { $0.append(name) } } })
        store.state.$engine.withLock { $0 = .stopped(machine: "default", otherRunning: nil) }
        await store.send(.engineOff(.start))
        await store.finish()
        #expect(started.value == ["default"])
    }

    @Test func CASE_IMAGES_22_every_menu_command_reaches_the_page() async {
        // images-S20: each item of the Images menus does something on the page (the root forwards its id to `menuCommand`).
        let expected: [String: ImagesFeature.Action?] = [
            ImagesCommands.pull: .pullTapped, ImagesCommands.prune: .pruneTapped, ImagesCommands.delete: .deleteSelectedTapped,
            ImagesCommands.refresh: .refreshTapped, ImagesCommands.search: nil, ImagesCommands.importImage: .importTapped,
        ]
        #expect(Set(expected.keys) == Set(ImagesCommands.commands.map(\.id)))
        for command in ImagesCommands.commands {
            let store = loadedStore(deps: { $0.imagesClient.list = { _ in sample }; $0.importFileClient.choose = { _, _ in nil } })
            store.exhaustivity = .off
            let row = store.state.rows.first { $0.repository == "redis" }!
            await store.send(.rowTapped(row.id))
            await store.send(.menuCommand(command.id))
            if let action = expected[command.id] ?? nil {
                await store.receive(action)
            } else {
                #expect(store.state.searchFocused, "\(command.id) did nothing")
            }
            await store.finish()
        }
    }

    @Test func CASE_IMAGES_06_search_filters() async {
        let store = loadedStore()
        await store.send(.searchChanged("post")) { $0.search = "post" }
        #expect(store.state.rows.map(\.repository) == ["postgres"])
        #expect(store.state.subtitle == "1 of 4 images")
        await store.send(.searchChanged("1.27")) { $0.search = "1.27" }
        #expect(store.state.rows.map(\.repository) == ["nginx"])
        await store.send(.searchChanged("0000000000000000000000000000000000000000000000000000000000000002")) { $0.search = "0000000000000000000000000000000000000000000000000000000000000002" }
        #expect(store.state.rows.map(\.repository) == ["redis"])
    }

    @Test func CASE_IMAGES_07_search_no_match() async {
        let store = loadedStore()
        await store.send(.searchChanged("zzz")) { $0.search = "zzz" }
        #expect(store.state.rows.isEmpty)
        await store.send(.clearSearchTapped) { $0.search = "" }
        #expect(store.state.rows.count == 4)
    }

    @Test func CASE_IMAGES_08_sort_toggles() async {
        let store = loadedStore()
        #expect(store.state.rows.map(\.repository) == ["<none>", "nginx", "postgres", "redis"])
        await store.send(.sortTapped(.size)) { $0.sort = .size; $0.ascending = false }
        #expect(store.state.rows.map(\.repository) == ["postgres", "nginx", "redis", "<none>"])
        await store.send(.sortTapped(.size)) { $0.ascending = true }
        #expect(store.state.rows.map(\.repository) == ["<none>", "redis", "nginx", "postgres"])
        await store.send(.sortTapped(.created)) { $0.sort = .created; $0.ascending = false }
        #expect(store.state.rows.map(\.repository) == ["nginx", "postgres", "redis", "<none>"])
        await store.send(.sortTapped(.inUse)) { $0.sort = .inUse; $0.ascending = false }
        #expect(store.state.rows.first?.repository == "nginx")
        await store.send(.sortTapped(.repository)) { $0.sort = .repository; $0.ascending = true }
    }

    @Test func CASE_IMAGES_09_select_shows_details() async {
        // The details name the containers that use the image (found by their image reference), so a blocked delete can be followed.
        let store = loadedStore(deps: {
            $0.containersClient.list = { _ in
                [Container(id: "c1", name: "shop-db-1", image: "postgres:16", state: .running, status: "Up", created: t0),
                 Container(id: "c2", name: "web-1", image: "nginx:1.27", state: .running, status: "Up", created: t0)]
            }
        })
        let postgres = store.state.rows.first { $0.repository == "postgres" }!
        await store.send(.rowTapped(postgres.id)) { $0.selection = postgres.id }
        await store.receive(\.usersLoaded) { $0.users = [.init(id: "c1", name: "shop-db-1")] }
        #expect(store.state.selectedRow?.image.architecture == "")   // m3-rev-3-03: not known, so not shown (it was claimed to be arm64)
        await store.send(.rowTapped(postgres.id)) { $0.selection = nil; $0.users = [] }
        let redis = store.state.rows.first { $0.repository == "redis" }!
        await store.send(.rowTapped(redis.id)) { $0.selection = redis.id }
        await store.send(.escapePressed) { $0.selection = nil }
    }

    @Test func CASE_IMAGES_10_delete_unused() async {
        let removed = LockIsolated<[String]>([])
        let store = loadedStore(deps: {
            $0.imagesClient.remove = { machine, id, force in
                #expect(machine == "default"); #expect(!force)
                removed.withValue { $0.append(id) }
            }
        })
        let row = store.state.rows.first { $0.repository == "redis" }!
        await store.send(.deleteTapped(row.id)) { $0.dialog = .delete(row) }
        await store.send(.dialogDismissed) { $0.dialog = nil }
        #expect(removed.value.isEmpty)
        await store.send(.deleteTapped(row.id)) { $0.dialog = .delete(row) }
        await store.send(.deleteConfirmed) { $0.dialog = nil; $0.isWorking = true }
        await store.receive(\.deleteResponse) {
            $0.isWorking = false
            $0.images.removeAll { $0.id == row.image.id }
            $0.toast = "Deleted redis:7"
        }
        await store.receive(\.toastCleared) { $0.toast = nil }
        #expect(removed.value == ["redis:7"])
    }

    @Test func CASE_IMAGES_20_delete_one_tag_of_many() async {
        // `docker rmi redis:7` untags: another tag of the same image stays, and the image stays with it. A dangling image goes by id.
        let removed = LockIsolated<[String]>([])
        var two = img(9, "redis:7", mb: 117)
        two.tags.append("redis:latest")
        let store = loadedStore([two, img(4, nil, mb: 88)], deps: {
            $0.imagesClient.remove = { _, id, _ in removed.withValue { $0.append(id) } }
        })
        let row = store.state.rows.first { $0.reference == "redis:7" }!
        await store.send(.deleteTapped(row.id)) { $0.dialog = .delete(row) }
        await store.send(.deleteConfirmed) { $0.dialog = nil; $0.isWorking = true }
        await store.receive(\.deleteResponse) { $0.isWorking = false; $0.images[0].tags = ["redis:latest"]; $0.toast = "Deleted redis:7" }
        await store.receive(\.toastCleared) { $0.toast = nil }
        let dangling = store.state.rows.first { $0.reference == nil }!
        await store.send(.deleteTapped(dangling.id)) { $0.dialog = .delete(dangling) }
        await store.send(.deleteConfirmed) { $0.dialog = nil; $0.isWorking = true }
        await store.receive(\.deleteResponse) { $0.isWorking = false; $0.images.removeAll { $0.isDangling }; $0.toast = "Deleted \(dangling.displayName)" }
        await store.receive(\.toastCleared) { $0.toast = nil }
        #expect(removed.value == ["redis:7", dangling.image.id])
    }

    @Test func CASE_IMAGES_11_delete_blocked_in_use() async {
        let opened = LockIsolated<[NavigationRequest]>([])
        let store = loadedStore(deps: {
            $0.navigator.open = { request in opened.withValue { $0.append(request) } }
            $0.containersClient.list = { _ in [Container(id: "c2", name: "web-1", image: "nginx:1.27", state: .running, status: "Up", created: t0)] }
        })
        let row = store.state.rows.first { $0.repository == "nginx" }!
        await store.send(.deleteTapped(row.id)) { $0.dialog = .blocked(row) }
        await store.send(.dialogDismissed) { $0.dialog = nil }
        await store.send(.deleteTapped(row.id)) { $0.dialog = .blocked(row) }
        await store.send(.blockedShowContainersTapped) { $0.dialog = nil }
        await store.finish()
        #expect(opened.value == [NavigationRequest(page: .containers, selection: "c2")])
        #expect(store.state.images.count == 4)
    }

    @Test func CASE_IMAGES_12_delete_failure_toast() async {
        let store = loadedStore(deps: {
            $0.imagesClient.remove = { _, _, _ in throw DeskError(.commandFailed, "Docker refused to remove the image") }
        })
        let row = store.state.rows.first { $0.repository == "redis" }!
        await store.send(.deleteTapped(row.id)) { $0.dialog = .delete(row) }
        await store.send(.deleteConfirmed) { $0.dialog = nil; $0.isWorking = true }
        await store.receive(\.deleteResponse) {
            $0.isWorking = false
            $0.toast = "Could not delete redis:7: Docker refused to remove the image"
        }
        await store.receive(\.toastCleared) { $0.toast = nil }
        #expect(store.state.images.count == 4)
    }

    @Test func CASE_IMAGES_13_prune_confirm_preview() async {
        let store = loadedStore()
        #expect(store.state.prunable(all: false).count == 1)
        #expect(store.state.prunable(all: true).count == 2)
        await store.send(.pruneTapped) { $0.dialog = .prune }
        await store.send(.pruneAlsoTaggedChanged(true)) { $0.pruneAlsoTagged = true }
        await store.send(.dialogDismissed) { $0.dialog = nil }

        let nothing = loadedStore([img(1, "nginx:1.27", mb: 10, containers: 1)])
        await nothing.send(.pruneTapped) { $0.toast = "No unused images to prune" }
        await nothing.receive(\.toastCleared) { $0.toast = nil }
    }

    @Test func CASE_IMAGES_14_prune_result() async {
        let seen = LockIsolated<Bool?>(nil)
        let dangling = sample[3]
        let store = loadedStore(deps: {
            $0.imagesClient.prune = { _, all in
                seen.setValue(all)
                return PruneResult(deleted: [dangling.id], reclaimedBytes: dangling.sizeBytes)
            }
        })
        await store.send(.pruneTapped) { $0.dialog = .prune }
        await store.send(.pruneConfirmed) { $0.dialog = nil; $0.isWorking = true }
        await store.receive(\.pruneResponse) {
            $0.isWorking = false
            $0.images.removeAll { $0.id == dangling.id }
            $0.pruneNote = .init(reclaimedBytes: 88 << 20, removed: 1)
        }
        #expect(seen.value == false)
        #expect(store.state.pruneNote?.reclaimedBytes == 88 << 20)
        await store.send(.dismissPruneNote) { $0.pruneNote = nil }
    }

    @Test func CASE_IMAGES_15_pull_search_and_reference() async {
        let store = TestStore(initialState: PullFeature.State(machine: "default")) { PullFeature() } withDependencies: {
            $0.continuousClock = ImmediateClock()
            $0.imagesClient = .fake(World(scenario: .busy20, delay: .zero))
        }
        #expect(store.state.canPull == false)
        #expect(ImageReferenceText.check("") == .empty)
        #expect(ImageReferenceText.check("Nginx Latest") != .ok)
        #expect(ImageReferenceText.check("nginx:") != .ok)
        #expect(ImageReferenceText.check("ghcr.io/acme/app:2.0") == .ok)
        #expect(ImageReferenceText.check("localhost:5000/app") == .ok)
        await store.send(.referenceChanged("post")) { $0.reference = "post"; $0.isSearching = true }
        // The fake world's Docker Hub (ImagesClient.search and tags, as the live backend answers them).
        let found = [CatalogImage(name: "postgres", summary: "The PostgreSQL object-relational database system.", stars: 14_200, isOfficial: true)]
        await store.receive(\.searchResponse) { $0.results = found; $0.isSearching = false }
        await store.receive(\.tagsResponse)    // "post" is no repository: no tags
        await store.send(.referenceChanged("ghcr.io/acme/app:2.0")) { $0.reference = "ghcr.io/acme/app:2.0"; $0.isSearching = true; $0.results = found }
        await store.receive(\.searchResponse) { $0.results = []; $0.isSearching = false }
        await store.receive(\.tagsResponse)
        #expect(store.state.canPull)
        await store.send(.referenceChanged("")) { $0.reference = ""; $0.results = []; $0.isSearching = false }
    }

    @Test func CASE_IMAGES_16_pull_tag_picker() async {
        let store = TestStore(initialState: PullFeature.State(machine: "default")) { PullFeature() } withDependencies: {
            $0.continuousClock = ImmediateClock()
            $0.imagesClient = .fake(World(scenario: .busy20, delay: .zero))
        }
        let postgres = CatalogImage(name: "postgres", summary: "The PostgreSQL object-relational database system.", stars: 14_200, isOfficial: true)
        await store.send(.resultTapped(postgres)) { $0.reference = "postgres" }
        await store.receive(\.tagsResponse) { $0.tags = ["latest", "1.27", "1.27-alpine", "1.26"] }
        #expect(store.state.tags.first == "latest")
        await store.send(.tagPicked("1.27")) { $0.reference = "postgres:1.27" }
        #expect(store.state.selectedTag == "1.27")
        #expect(store.state.canPull)
    }

    @Test func CASE_IMAGES_17_pull_progress_layers() async {
        let store = TestStore(initialState: PullFeature.State(machine: "default", reference: "postgres:16")) { PullFeature() } withDependencies: {
            $0.imagesClient.pull = { _, reference in
                #expect(reference == "postgres:16")
                return AsyncThrowingStream { c in
                    c.yield(PullProgress(status: "Pulling from postgres"))
                    c.yield(PullProgress(layer: "aaa", status: "Pulling fs layer"))
                    c.yield(PullProgress(layer: "aaa", status: "Downloading", currentBytes: 4, totalBytes: 8))
                    c.yield(PullProgress(layer: "aaa", status: "Pull complete"))
                    c.finish()
                }
            }
        }
        await store.send(.pullTapped) { $0.phase = .pulling; $0.overall = "Contacting the registry" }
        await store.receive(\.progress) { $0.overall = "Pulling from postgres" }
        await store.receive(\.progress) { $0.layers = [.init(id: "aaa", status: "Pulling fs layer")] }
        await store.receive(\.progress) { $0.layers[0].status = "Downloading"; $0.layers[0].current = 4; $0.layers[0].total = 8 }
        await store.receive(\.progress) { $0.layers[0].status = "Pull complete" }
        await store.receive(\.finished) { $0.phase = .done("postgres:16"); $0.pulled = "postgres:16" }
        await store.receive(\.delegate)
        #expect(store.state.layers[0].fraction == 1)
        await store.send(.closeTapped)
        await store.receive(\.delegate)

        // The page reloads when a pull is done: the new image is in the list.
        let pulled = img(7, "postgres:16", mb: 438)
        let page = loadedStore([], configure: { $0.pull = PullFeature.State(machine: "default") }, deps: { $0.imagesClient.list = { _ in [pulled] } })
        page.exhaustivity = .off
        await page.send(.pull(.presented(.delegate(.pulled("postgres:16")))))
        await page.receive(\.loaded)
        #expect(page.state.images == [pulled])
    }

    @Test func CASE_IMAGES_18_pull_failure_retry() async {
        let attempts = LockIsolated(0)
        let store = TestStore(initialState: PullFeature.State(machine: "default", reference: "acme/does-not-exist")) { PullFeature() } withDependencies: {
            $0.imagesClient.pull = { _, _ in
                attempts.withValue { $0 += 1 }
                let n = attempts.value
                return AsyncThrowingStream { c in
                    if n == 1 { c.finish(throwing: DeskError(.imageNotFound, "pull access denied for acme/does-not-exist")) } else { c.finish() }
                }
            }
        }
        await store.send(.pullTapped) { $0.phase = .pulling; $0.overall = "Contacting the registry" }
        await store.receive(\.finished) { $0.phase = .failed("pull access denied for acme/does-not-exist") }
        #expect(store.state.reference == "acme/does-not-exist")
        await store.send(.retryTapped) { $0.phase = .pulling; $0.overall = "Contacting the registry" }
        await store.receive(\.finished) { $0.phase = .done("acme/does-not-exist:latest"); $0.pulled = "acme/does-not-exist:latest" }
        await store.receive(\.delegate)
    }

    @Test func CASE_IMAGES_19_pull_cancel_and_machine_change() async {
        // Cancel stops the pull and returns to the form; Close is ignored while pulling.
        let store = TestStore(initialState: PullFeature.State(machine: "default", reference: "redis:7")) { PullFeature() } withDependencies: {
            $0.imagesClient.pull = { _, _ in AsyncThrowingStream { _ in } }
        }
        await store.send(.pullTapped) { $0.phase = .pulling; $0.overall = "Contacting the registry" }
        await store.send(.closeTapped)
        await store.send(.cancelTapped) { $0.phase = .form; $0.overall = "" }

        // Coming back refreshes quietly; Docker refusing (the machine stopping) keeps what is shown, the engine-off state speaks.
        let away = loadedStore(deps: {
            $0.imagesClient.list = { _ in throw DeskError.machineNotRunning("default") }
        })
        away.exhaustivity = .off
        away.state.$engine.withLock { $0 = .running(machine: "default") }
        await away.send(.onAppear)
        await away.receive(\.loaded)
        #expect(away.state.phase == .loaded && away.state.images == sample)
        await away.skipInFlightEffects()

        // The page reloads when the selected machine changes.
        let asked = LockIsolated<[String]>([])
        let page = loadedStore(deps: {
            $0.imagesClient.list = { machine in asked.withValue { $0.append(machine) }; return [] }
        })
        // The watch starts on appear: changing the shared machine afterwards reaches the page without a hand-sent action.
        page.exhaustivity = .off
        await page.send(.onAppear)
        page.state.$machine.withLock { $0 = "work" }
        await page.receive(\.machineChanged)
        await page.receive(\.loaded)
        #expect(asked.value == ["default", "work"])   // the quiet refresh on appear, then the new machine
        await page.skipInFlightEffects()
    }

    /// T12 (EV-01): between Colima saying running and Docker answering, the page keeps the starting state and asks again every second; the
    /// first list ends the wait (never blank).
    @Test func CASE_IMAGES_33_docker_gap_keeps_the_starting_state() async {
        let clock = TestClock()
        let answers = LockIsolated(0)
        var state = ImagesFeature.State()
        state.$machine.withLock { $0 = "default" }
        var op = DeskOperation(kind: .start, machine: "default", state: .running, started: t0)
        op.steps = [OperationStep(step: .docker, status: .running, started: t0)]
        state.$engine.withLock { $0 = .starting(machine: "default", progress: OperationProgress(op, now: t0 + 8)) }
        let store = TestStore(initialState: state) { ImagesFeature() } withDependencies: {
            $0.continuousClock = clock
            $0.date = DateGenerator { t0 + 8 }
            $0.imagesClient.list = { _ in
                answers.withValue { $0 += 1 }
                if answers.value < 2 { throw DeskError(.dockerUnreachable, "Cannot reach Docker") }
                return sample
            }
            $0.containersClient.list = { _ in [] }
        }
        store.exhaustivity = .off(showSkippedAssertions: false)
        await store.send(.engineChanged) { $0.startSeen = DockerWait(machine: "default", since: t0) }
        store.state.$engine.withLock { $0 = .running(machine: "default") }
        await store.send(.engineChanged) {
            $0.startSeen = nil
            $0.dockerWait = DockerWait(machine: "default", since: t0)
            $0.phase = .loading
        }
        await store.receive(\.loaded) { $0.phase = .idle; $0.dockerWait?.firstRefusal = t0 + 8 }
        #expect(store.state.dockerWait != nil && !store.state.hasAnswer)
        await clock.advance(by: .seconds(1))
        await store.receive(\.dockerWaitRetryDue)
        await store.receive(\.loaded) { $0.dockerWait = nil; $0.phase = .loaded }
        #expect(store.state.images == sample)
    }

    /// Parity I3: an image of another architecture than the machine's carries a badge on its row ("amd64"); the machine's own or an unknown
    /// architecture carries none; Colima's names count as Docker's.
    @Test func CASE_IMAGES_34_architecture_badge() {
        #expect(ImageArch.badge("amd64", native: "arm64") == "amd64")
        #expect(ImageArch.badge("arm64", native: "arm64") == nil)
        #expect(ImageArch.badge("", native: "arm64") == nil)
        #expect(ImageArch.badge("x86_64", native: "arm64") == "amd64")
        #expect(ImageArch.badge("arm64", native: "aarch64") == nil)
        #expect(ImageArch.badge("arm64", native: "amd64") == "arm64")
    }

    /// Parity I1: Import asks for an archive, loads it with the bytes sent so far, names what Docker loaded and reads the list again; a bad
    /// archive says so in plain words with Choose Another File…; cancel in the open panel does nothing.
    @Test func CASE_IMAGES_35_import_loads_an_archive() async {
        let file = URL(fileURLWithPath: "/tmp/hello-import.tar")
        let chosen = LockIsolated<URL?>(file)
        let lists = LockIsolated(0)
        let store = loadedStore(sample, deps: { deps in
            deps.importFileClient.choose = { _, extensions in #expect(extensions == ["tar"]); return chosen.value }
            deps.imagesClient.load = { machine, url in
                #expect(machine == "default" && url == file)
                return AsyncThrowingStream { c in
                    c.yield(UploadProgress(sentBytes: 2 << 20, totalBytes: 4 << 20))
                    c.yield(UploadProgress(sentBytes: 4 << 20, totalBytes: 4 << 20, made: ["hello-import:latest"]))
                    c.finish()
                }
            }
            deps.imagesClient.list = { _ in lists.withValue { $0 += 1 }; return sample }
        })
        store.exhaustivity = .off(showSkippedAssertions: false)
        await store.send(.importTapped)
        await store.receive(\.importFileChosen) { $0.importing = ImportFeature.State(machine: "default", file: file) }
        await store.receive(\.importing.presented.start)
        await store.receive(\.importing.presented.progressed) { $0.importing?.phase = .sending(UploadProgress(sentBytes: 2 << 20, totalBytes: 4 << 20)) }
        #expect(store.state.importing?.progressLine == "Sending hello-import.tar… \(PlainSize.disk(2 << 20)) of \(PlainSize.disk(4 << 20))")
        await store.receive(\.importing.presented.progressed) { $0.importing?.phase = .done(["hello-import:latest"]) }
        #expect(store.state.importing?.doneLine == "Loaded hello-import:latest.")
        await store.receive(\.importing.presented.delegate.loaded)
        await store.receive(\.loaded)
        #expect(lists.value == 1)
        await store.send(.importing(.presented(.closeTapped)))
        await store.receive(\.importing.presented.delegate.close) { $0.importing = nil }
        // Cancel in the open panel: nothing opens.
        chosen.setValue(nil)
        await store.send(.importTapped)
        await store.receive(\.importFileChosen)
        #expect(store.state.importing == nil)
    }

    @Test func CASE_IMAGES_36_import_failure_in_plain_words() async {
        let file = URL(fileURLWithPath: "/tmp/notes.txt")
        let store = TestStore(initialState: ImportFeature.State(machine: "default", file: file)) { ImportFeature() } withDependencies: {
            $0.imagesClient.load = { _, _ in
                AsyncThrowingStream { $0.finish(throwing: DeskError(.invalidInput, "Docker could not load this file: unexpected EOF", recovery: "Choose an archive made by docker save")) }
            }
        }
        await store.send(.start)
        await store.receive(\.failed) { $0.phase = .failed("Docker could not load this file: unexpected EOF. Choose an archive made by docker save.") }
        await store.send(.chooseAnotherTapped)
        await store.receive(\.delegate.chooseAnother)
        #expect(ImportSheetView.message(machine: "default") == "Loads the images of an archive made by docker save into the machine default.")
    }

    /// Parity I4: the detail pane's Terminal tab opens a shell in a temporary container of the image; leaving the tab (or the row, or the
    /// page) removes the container; a container that starts after its tab closed goes at once.
    @Test func CASE_IMAGES_37_terminal_tab_uses_a_temporary_container() async {
        let removed = LockIsolated<[String]>([])
        let store = loadedStore(sample, deps: { $0.imagesClient.removeScratch = { _, id in removed.withValue { $0.append(id) } } })
        store.exhaustivity = .off(showSkippedAssertions: false)
        let row = store.state.rows.first { $0.repository == "redis" }!
        await store.send(.rowTapped(row.id)) { $0.selection = row.id }
        await store.send(.detailTabSelected(.terminal)) { $0.detailTab = .terminal }
        #expect(store.state.terminalOpener != nil)
        await store.send(.scratchStarted(row.id, "tmp1")) { $0.scratch = "tmp1" }
        await store.send(.detailTabSelected(.info)) { $0.detailTab = .info; $0.scratch = nil }
        await store.finish()
        #expect(removed.value == ["tmp1"])
        // Started after the tab closed: removed at once, never kept.
        await store.send(.scratchStarted(row.id, "tmp2"))
        await store.finish()
        #expect(removed.value == ["tmp1", "tmp2"] && store.state.scratch == nil)
        // Hiding the page closes the tab and removes its container.
        await store.send(.detailTabSelected(.terminal))
        await store.send(.scratchStarted(row.id, "tmp3")) { $0.scratch = "tmp3" }
        await store.send(.eventsStopped) { $0.detailTab = .info; $0.scratch = nil }
        await store.finish()
        #expect(removed.value == ["tmp1", "tmp2", "tmp3"])
        #expect(ImagesFeature.DetailTab.allCases.map(\.title) == ["Info", "Terminal", "Files"])
    }

    /// Parity I4: the Files tab opens the shared Files browser on a container of the image that is created and never started; leaving the
    /// tab removes it.
    @Test func CASE_IMAGES_38_files_tab_on_a_created_container() async {
        let removed = LockIsolated<[String]>([])
        let store = loadedStore(sample, deps: {
            $0.imagesClient.createScratch = { machine, reference in #expect(machine == "default" && reference == "redis:7"); return "c1" }
            $0.imagesClient.removeScratch = { _, id in removed.withValue { $0.append(id) } }
        })
        store.exhaustivity = .off(showSkippedAssertions: false)
        let row = store.state.rows.first { $0.reference == "redis:7" }!
        await store.send(.rowTapped(row.id))
        await store.send(.detailTabSelected(.files)) { $0.detailTab = .files }
        await store.receive(\.filesContainerCreated) {
            $0.scratch = "c1"
            $0.files = FilesFeature.State(machine: "default", containerID: "c1", name: row.displayName, path: "/")
        }
        await store.send(.detailTabSelected(.info)) { $0.detailTab = .info; $0.scratch = nil; $0.files = nil }
        await store.finish()
        #expect(removed.value == ["c1"])
    }
}
