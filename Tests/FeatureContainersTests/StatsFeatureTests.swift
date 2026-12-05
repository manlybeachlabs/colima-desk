import ComposableArchitecture
import DeskKit
import Foundation
import Testing
@testable import FeatureContainers

private let epoch = Date(timeIntervalSince1970: 1_800_000_000)

private func reading(_ id: String = "web", t: Double, cpu: Double = 10, mem: Int64 = 100 << 20, limit: Int64 = 1 << 30,
                     rx: Int64 = 0, tx: Int64 = 0, read: Int64 = 0, write: Int64 = 0) -> ContainerStats {
    ContainerStats(containerID: id, time: epoch.addingTimeInterval(t), cpuPercent: cpu, memoryBytes: mem, memoryLimitBytes: limit,
                   networkRxBytes: rx, networkTxBytes: tx, blockReadBytes: read, blockWriteBytes: write)
}

private func state(_ target: StatsTarget = .container(id: "web", name: "web")) -> StatsFeature.State {
    StatsFeature.State(target: target, machine: "default")
}

extension ContainersListTests {
@MainActor @Suite struct StatsFeatureTests {
    @Test func S40_loadingUntilFirstSample() async {
        let gate = AsyncStream<Void>.makeStream()
        let store = TestStore(initialState: state()) { StatsFeature() } withDependencies: {
            $0.statsClient.container = { _, _ in
                AsyncThrowingStream { c in
                    Task { for await _ in gate.stream {}; c.yield(reading(t: 0)); c.finish(throwing: CancellationError()) }
                }
            }
        }
        await store.send(.onAppear) { $0.phase = .loading }
        #expect(store.state.latest == nil)
        await store.send(.readings([reading(t: 0)])) {
            $0.phase = .live
            $0.memberCount = 1
            $0.points = [StatsPoint(time: epoch, cpuPercent: 10, memoryBytes: 100 << 20, memoryLimitBytes: 1 << 30, receiveRate: 0, sendRate: 0, readRate: 0, writeRate: 0)]
            $0.totals = StatsTotals(time: epoch, received: 0, sent: 0, read: 0, written: 0)
        }
        gate.continuation.finish()
        await store.send(.onDisappear) { $0.phase = .idle }
    }

    @Test func S41_currentValues() {
        let (point, _) = StatsMath.sum([reading(t: 0, cpu: 12.34, mem: 512 << 20, limit: 2 << 30)])!
        #expect(StatsText.cpu(point.cpuPercent) == "12.3 %")
        #expect(StatsText.memory(used: point.memoryBytes, limit: point.memoryLimitBytes) == "0.5 GB of 2 GB")
        #expect(StatsText.memoryShare(used: point.memoryBytes, limit: point.memoryLimitBytes) == 25)
        var p = point
        p.receiveRate = 2_000_000; p.sendRate = 0; p.readRate = 500_000; p.writeRate = 1_500
        #expect(StatsText.network(p) == "↓ 2 MB/s  ↑ 0 KB/s")
        #expect(StatsText.disk(p) == "R 500 KB/s  W 2 KB/s")
    }

    @Test func S42_windowKeepsTwoMinutes() {
        var points: [StatsPoint] = []
        var totals: StatsTotals?
        for t in stride(from: 0.0, through: 300, by: 1) { StatsMath.append([reading(t: t)], to: &points, previous: &totals) }
        #expect(points.count == 121)
        #expect(points.first!.time == epoch.addingTimeInterval(180))
        #expect(points.last!.time.timeIntervalSince(points.first!.time) <= StatsMath.windowSeconds)
    }

    @Test func S43_ratesFromTotals() {
        var points: [StatsPoint] = []
        var totals: StatsTotals?
        StatsMath.append([reading(t: 0, rx: 1_000, tx: 0, read: 0, write: 100)], to: &points, previous: &totals)
        StatsMath.append([reading(t: 2, rx: 5_000, tx: 400, read: 2_000, write: 100)], to: &points, previous: &totals)
        #expect(points[1].receiveRate == 2_000)
        #expect(points[1].sendRate == 200)
        #expect(points[1].readRate == 1_000)
        #expect(points[1].writeRate == 0)
        StatsMath.append([reading(t: 3, rx: 10, tx: 0)], to: &points, previous: &totals)
        #expect(points[2].receiveRate == 0)
        StatsMath.append([reading(t: 3, rx: 99)], to: &points, previous: &totals)
        #expect(points.count == 3)
    }

    @Test func S44_groupSumsMembers() async {
        let target = StatsTarget.group(name: "shop", ids: ["a", "b"])
        let store = TestStore(initialState: state(target)) { StatsFeature() } withDependencies: {
            $0.statsClient.all = { _ in AsyncThrowingStream { _ in } }
        }
        await store.send(.onAppear) { $0.phase = .loading }
        let tick = [reading("a", t: 0, cpu: 10, mem: 100, limit: 1000, rx: 100), reading("b", t: 0, cpu: 5, mem: 50, limit: 1000, rx: 50), reading("other", t: 0, cpu: 99)]
        await store.send(.readings(tick)) {
            $0.phase = .live
            $0.memberCount = 2
            $0.points = [StatsPoint(time: epoch, cpuPercent: 15, memoryBytes: 150, memoryLimitBytes: 2000, receiveRate: 0, sendRate: 0, readRate: 0, writeRate: 0)]
            $0.totals = StatsTotals(time: epoch, received: 150, sent: 0, read: 0, written: 0)
        }
        #expect(StatsText.members(2) == "2 containers summed")
        await store.send(.onDisappear) { $0.phase = .idle }
    }

    @Test func S45_notRunning() async {
        let store = TestStore(initialState: state()) { StatsFeature() } withDependencies: {
            $0.statsClient.container = { _, _ in AsyncThrowingStream { $0.finish() } }
        }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.receive(.streamEnded) { $0.phase = .notRunning }
    }

    @Test func S46_errorAndRetry() async {
        let calls = LockIsolated(0)
        let store = TestStore(initialState: state()) { StatsFeature() } withDependencies: {
            $0.statsClient.container = { _, _ in
                let n = calls.withValue { $0 += 1; return $0 }
                return AsyncThrowingStream { c in
                    if n == 1 { c.finish(throwing: DeskError(.dockerUnreachable, "Docker is not answering", recovery: "Start the machine")) }
                }
            }
        }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.receive(.failed(DeskError(.dockerUnreachable, "Docker is not answering", recovery: "Start the machine"))) {
            $0.phase = .failed(message: "Docker is not answering", recovery: "Start the machine")
        }
        await store.send(.retry) { $0.phase = .loading }
        await store.send(.onDisappear) { $0.phase = .idle }
        #expect(calls.value == 2)
    }

    @Test func S47_pauseResume() async {
        let store = TestStore(initialState: state()) { StatsFeature() } withDependencies: {
            $0.statsClient.container = { _, _ in AsyncThrowingStream { _ in } }
        }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.send(.readings([reading(t: 0)])) {
            $0.phase = .live; $0.memberCount = 1
            $0.points = [StatsPoint(time: epoch, cpuPercent: 10, memoryBytes: 100 << 20, memoryLimitBytes: 1 << 30, receiveRate: 0, sendRate: 0, readRate: 0, writeRate: 0)]
            $0.totals = StatsTotals(time: epoch, received: 0, sent: 0, read: 0, written: 0)
        }
        await store.send(.togglePause) { $0.phase = .paused }
        await store.send(.readings([reading(t: 1)]))
        #expect(store.state.points.count == 1)
        await store.send(.togglePause) { $0.phase = .loading; $0.memberCount = 0 }
        await store.send(.onDisappear) { $0.phase = .idle }
    }

    @Test func S48_leavingStops() async {
        let cancelled = LockIsolated(false)
        let store = TestStore(initialState: state()) { StatsFeature() } withDependencies: {
            $0.statsClient.container = { _, _ in
                AsyncThrowingStream { c in c.onTermination = { _ in cancelled.setValue(true) } }
            }
        }
        await store.send(.onAppear) { $0.phase = .loading }
        await store.send(.onDisappear) { $0.phase = .idle }
        for _ in 0..<50 where !cancelled.value { try? await Task.sleep(for: .milliseconds(20)) }
        #expect(cancelled.value)
    }

    @Test func S60_sampleDiskSeriesIsSmooth() {
        let (points, _) = StatsSurfaces.series()
        for pick in [\StatsPoint.readRate, \StatsPoint.writeRate] {
            let rates = points.dropFirst().map { $0[keyPath: pick] }
            #expect(rates.allSatisfy { $0 > 0 })
            // a square wave has two levels; a plausible series has many distinct values and no jump above half the peak between neighbours
            #expect(Set(rates.map { Int($0 / 1_000) }).count > 20)
            let peak = rates.max() ?? 0
            #expect(zip(rates, rates.dropFirst()).allSatisfy { abs($0 - $1) < peak / 2 })
        }
    }

    @Test func S49_longNamesAndBigGroups() {
        let name = String(repeating: "very-long-container-name-", count: 8)
        let ids = (0..<20).map { "c\($0)" }
        let target = StatsTarget.group(name: name, ids: ids)
        #expect(target.title == name)
        #expect(target.ids.count == 20)
        let sum = StatsMath.sum(ids.map { reading($0, t: 0, cpu: 1) })!
        #expect(sum.point.cpuPercent == 20)
        #expect(StatsText.members(1) == "1 container summed")
        let one = StatsFeature.State(machine: "default", containerID: "0123456789abcdef")
        #expect(one.target == .container(id: "0123456789abcdef", name: "0123456789ab"))
    }
}
}
