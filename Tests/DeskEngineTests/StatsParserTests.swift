import DeskKit
import Foundation
import Testing
@testable import DeskEngine

struct StatsParserTests {
    func parse(_ name: String, baseline: DockerStats.Baseline = .init()) throws -> (ContainerStats, DockerStats.Baseline) {
        var baseline = baseline
        let sample = try DockerStats.sample(from: golden(name), containerID: "fallback", baseline: &baseline)
        return (sample, baseline)
    }

    @Test func S01_cpuFromDeltas() throws {
        let (sample, _) = try parse("stats-v2.json")
        #expect(sample.cpuPercent == 20)
        #expect(sample.containerID == "abc123")
        #expect(sample.pids == 4)
        #expect(sample.memoryLimitBytes == 2_000_000_000)
    }

    @Test func S02_firstSampleZeroCPU() throws {
        let (first, baseline) = try parse("stats-first.json")
        #expect(first.cpuPercent == 0)
        #expect(first.memoryBytes == 70_000_000)
        #expect(first.networkRxBytes == 1024)
        #expect(first.blockReadBytes == 5120)
        // The next sample of the same stream uses the last reading as its baseline.
        var baseline2 = baseline
        var json = try JSONSerialization.jsonObject(with: golden("stats-first.json")) as! [String: Any]
        var cpu = json["cpu_stats"] as! [String: Any]
        cpu["system_cpu_usage"] = 48_000_000_000
        var usage = cpu["cpu_usage"] as! [String: Any]
        usage["total_usage"] = 1_600_000_000
        cpu["cpu_usage"] = usage
        json["cpu_stats"] = cpu
        let second = try DockerStats.sample(from: JSONSerialization.data(withJSONObject: json), containerID: "x", baseline: &baseline2)
        #expect(second.cpuPercent == 40)
    }

    @Test func S03_memoryWithoutCache() throws {
        #expect(try parse("stats-v2.json").0.memoryBytes == 70_000_000)
        #expect(try parse("stats-v1.json").0.memoryBytes == 70_000_000)
    }

    @Test func S04_networkSums() throws {
        let sample = try parse("stats-v2.json").0
        #expect(sample.networkRxBytes == 1024)
        #expect(sample.networkTxBytes == 512)
    }

    @Test func S05_blockSums() throws {
        let sample = try parse("stats-v2.json").0
        #expect(sample.blockReadBytes == 5120)
        #expect(sample.blockWriteBytes == 10240)
    }

    @Test func S09_totals() {
        let now = Date()
        let samples = (1...3).map { ContainerStats(containerID: "c\($0)", time: now, cpuPercent: Double($0), memoryBytes: Int64($0) * 10, memoryLimitBytes: 100,
                                                    networkRxBytes: 1, networkTxBytes: 2, blockReadBytes: 3, blockWriteBytes: 4, pids: 1) }
        let total = DockerStats.totals(samples)
        #expect(total.containerID == "total")
        #expect(total.cpuPercent == 6)
        #expect(total.memoryBytes == 60)
        #expect(total.networkRxBytes == 3 && total.networkTxBytes == 6)
        #expect(total.blockReadBytes == 9 && total.blockWriteBytes == 12)
        #expect(total.pids == 3)
    }

    @Test func S07_stoppedGoldenIsZeros() throws {
        let sample = try parse("stats-stopped.json").0
        #expect(sample.cpuPercent == 0 && sample.memoryBytes == 0 && sample.networkRxBytes == 0 && sample.blockReadBytes == 0 && sample.pids == 0)
    }

    @Test func S06_streamSplitsLinesAcrossPieces() async throws {
        let line = try JSONSerialization.data(withJSONObject: JSONSerialization.jsonObject(with: golden("stats-v2.json")), options: [.sortedKeys])
        let body = line + Data("\n".utf8) + line + Data("\r\n".utf8)
        let requester = CannedRequester(routes: ["/containers/abc123/stats": .success(body)], pieceSize: 97)
        var samples: [ContainerStats] = []
        for try await sample in DockerStats.stream("abc123", over: requester) { samples.append(sample) }
        #expect(samples.count == 2)
        #expect(samples.allSatisfy { $0.cpuPercent == 20 })
    }
}
