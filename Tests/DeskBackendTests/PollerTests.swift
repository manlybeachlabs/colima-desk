import DeskBackend
import DeskKit
import Foundation
import Testing

@Suite struct PollerTests {
    @Test
    func CASE_BKD_05_openWindowPollsFast() async {
        let backend = Backend(colima: FakeColima())
        await backend.beginLive()
        #expect(await backend.pollInterval() == .seconds(5))
    }

    @Test
    func CASE_BKD_05_savedRefreshIntervalApplies() async throws {
        let rig = Rig()
        await rig.backend.beginLive()
        #expect(await rig.backend.pollInterval() == .milliseconds(40))
        var settings = DeskSettings()
        settings.refreshSeconds = 10
        try await rig.clients.settings.save(settings)
        #expect(await rig.backend.pollInterval() == .seconds(10))
        // With no window the idle wait is never shorter than the chosen interval.
        await rig.backend.endLive()
        #expect(await rig.backend.pollInterval() == .seconds(10))
    }

    @Test
    func CASE_BKD_05_pollLoopRepeats() async {
        let rig = Rig()
        await rig.backend.beginLive()
        await rig.backend.startPolling()
        let polled = await eventually { await rig.colima.count("list") >= 3 }
        await rig.backend.stopPolling()
        #expect(polled)
    }

    @Test
    func CASE_BKD_06_noWindowPollsSlowly() async {
        let backend = Backend(colima: FakeColima())
        #expect(await backend.pollInterval() == .seconds(30))
        await backend.beginLive("menu")
        await backend.endLive("menu")
        #expect(await backend.pollInterval() == .seconds(30))
    }

    @Test
    func CASE_BKD_07_operationPollsEverySecond() async throws {
        let colima = FakeColima()
        await colima.hold("start:work")
        let backend = Backend(colima: colima)
        await backend.beginLive()
        let start = Task { try await backend.clients.machines.start("work") }
        #expect(await eventually { await backend.queue.isActive() })
        #expect(await backend.pollInterval() == .seconds(1))
        await colima.release("start:work")
        try await start.value
        #expect(await backend.pollInterval() == .seconds(5))
    }

    @Test
    func CASE_BKD_08_eventBurstRefreshesOnce() async throws {
        let rig = Rig()
        await rig.backend.pollOnce()
        #expect(await eventually { await rig.docker.openEventStreams == 1 })
        let before = await rig.docker.count("containers")
        for index in 0..<10 {
            await rig.docker.emit(ContainerEvent(action: "stop", id: "c\(index)", time: Date()))
        }
        #expect(await eventually { await rig.docker.count("containers") > before })
        try await Task.sleep(for: .milliseconds(200))
        #expect(await rig.docker.count("containers") == before + 1)
    }

    @Test
    func CASE_BKD_08_imageEventsRefreshImages() async throws {
        let rig = Rig()
        await rig.backend.pollOnce()
        #expect(await eventually { await rig.docker.openEventStreams == 1 })
        await rig.docker.emit(ContainerEvent(type: "image", action: "pull", id: "nginx", time: Date()))
        #expect(await eventually { await rig.docker.count("images") == 1 })
    }

    @Test
    func CASE_BKD_09_brokenEventStreamIsFollowedAgain() async throws {
        let rig = Rig()
        await rig.backend.pollOnce()
        #expect(await eventually { await rig.docker.openEventStreams == 1 })
        await rig.docker.breakEvents()
        #expect(await eventually { await !rig.backend.isFollowingEvents("default") })
        await rig.backend.pollOnce()
        #expect(await eventually { await rig.docker.eventStreamsOpened == 2 })
        #expect(await rig.backend.isFollowingEvents("default"))
    }

    @Test
    func CASE_BKD_09_failingColimaDoesNotStopPolling() async throws {
        let rig = Rig()
        await rig.colima.fail("list", with: FakeFailure(message: "colima hung"))
        await rig.backend.pollOnce()
        await rig.backend.pollOnce()
        #expect(await rig.backend.pollCount == 2)
        #expect(await rig.backend.store.state.problem?.message == "colima hung")
    }
}

extension PollerTests {
    /// A cancelled old event task finishing late must not drop the task that replaced it (stopPolling, then startPolling).
    @Test
    func CASE_BKD_09_restartedFollowKeepsItsTask() async throws {
        let rig = Rig()
        await rig.backend.pollOnce()
        #expect(await eventually { await rig.docker.openEventStreams == 1 })
        await rig.backend.stopPolling()
        await rig.backend.pollOnce()
        #expect(await eventually { await rig.docker.eventStreamsOpened == 2 })
        try await Task.sleep(for: .milliseconds(300))
        #expect(await rig.backend.isFollowingEvents("default"))
        await rig.backend.pollOnce()
        #expect(await rig.docker.eventStreamsOpened == 2)
    }
}
