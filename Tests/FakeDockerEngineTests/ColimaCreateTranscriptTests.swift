import Foundation
import Testing

/// The owner's case (M53): a first create that takes minutes, prints a download line and a `\r` bar, lists the profile from the VM step on,
/// and a failure that leaves a half-made profile. Real-speed runs with FAKE_COLIMA_FIRST_CREATE=2 so a test takes seconds.
@Suite(.timeLimit(.minutes(2))) struct ColimaCreateTranscriptTests {
    /// Runs fake-colima, collecting stderr chunks with their arrival time; `during` runs while it is going.
    static func run(_ env: FakeEnv, _ args: [String], extra: [String: String], during: () -> Void = {}) -> (code: Int32, chunks: [(Double, String)]) {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: TestPaths.tool("fake-colima"))
        p.arguments = args
        p.environment = env.env.merging(extra) { $1 }
        let pipe = Pipe()
        p.standardError = pipe
        p.standardOutput = FileHandle.nullDevice
        let start = Date()
        let lock = NSLock()
        nonisolated(unsafe) var chunks: [(Double, String)] = []
        pipe.fileHandleForReading.readabilityHandler = { h in
            let data = h.availableData
            guard !data.isEmpty else { return }
            lock.lock(); chunks.append((Date().timeIntervalSince(start), String(decoding: data, as: UTF8.self))); lock.unlock()
        }
        try! p.run()
        during()
        p.waitUntilExit()
        usleep(200_000)
        pipe.fileHandleForReading.readabilityHandler = nil
        lock.lock(); defer { lock.unlock() }
        return (p.terminationStatus, chunks)
    }

    static let real = ["FAKE_COLIMA_SPEED": "real", "FAKE_COLIMA_FIRST_CREATE": "2", "FAKE_COLIMA_TTY": "1", "FAKE_COLIMA_UNPACK": "0"]

    @Test func firstCreateDownloadsWithABarAndListsTheProfileFromTheVmStep() {
        let env = FakeEnv(scenario: "no-colima"); defer { env.cleanup() }
        nonisolated(unsafe) var listDuringDownload = ""
        nonisolated(unsafe) var listDuringVm = ""
        let r = Self.run(env, ["start", "-p", "work", "--activate=false"], extra: Self.real) {
            usleep(1_000_000)
            listDuringDownload = env.colima("list", "--json").out      // inside the download
            usleep(3_000_000)
            listDuringVm = env.colima("list", "--json").out            // inside the 9 s VM step
        }
        #expect(r.code == 0)
        let text = r.chunks.map(\.1).joined()
        let download = text.range(of: "downloading disk image ...")
        let vm = text.range(of: "creating and starting ...")
        #expect(download != nil && vm != nil && download!.lowerBound < vm!.lowerBound)
        #expect(text.filter { $0 == "\r" }.count >= 5, "the bar is carriage-return frames")
        #expect(text.contains("MiB / 300.00 MiB") && text.contains("100.00%"))
        // The download line came at the start, the VM line only after the bar's 2 s.
        let downloadAt = r.chunks.first { $0.1.contains("downloading disk image") }?.0 ?? 99
        let vmAt = r.chunks.first { $0.1.contains("creating and starting") }?.0 ?? 0
        #expect(downloadAt < 1 && vmAt - downloadAt >= 1.8, "download \(downloadAt) vm \(vmAt)")
        #expect(listDuringDownload.isEmpty, "no profile during the download")
        #expect(listDuringVm.contains("\"name\":\"work\"") && listDuringVm.contains("\"status\":\"Stopped\""))
        #expect(env.colima("list", "--json").out.contains("\"status\":\"Running\""))
    }

    /// Colima with no terminal prints only `downloading disk image ...` while the image file grows in its cache (raw transcript of the real
    /// 0.10.3): the fake does the same, a sparse file in the private cache that reaches the real image's size.
    @Test func withNoTerminalTheDownloadPrintsNoBarAndGrowsAFileInThePrivateCache() {
        let env = FakeEnv(scenario: "no-colima"); defer { env.cleanup() }
        let cache = env.dir + "/cache/colima/caches"
        nonisolated(unsafe) var during: Int64 = -1
        let r = Self.run(env, ["start", "-p", "work", "--activate=false"],
                         extra: ["FAKE_COLIMA_SPEED": "real", "FAKE_COLIMA_FIRST_CREATE": "2", "DESK_COLIMA_CACHE_DIR": cache]) {
            usleep(1_000_000)
            during = (try? FileManager.default.attributesOfItem(atPath: cache + "/fake-image-work.tmp")[.size] as? Int64) ?? -1
        }
        #expect(r.code == 0)
        let text = r.chunks.map(\.1).joined()
        #expect(text.contains("downloading disk image ...") && !text.contains("MiB /"), "no bar without a terminal")
        let end = (try? FileManager.default.attributesOfItem(atPath: cache + "/fake-image-work.tmp")[.size] as? Int64) ?? -1
        #expect(during > 0 && during < end, "grew: \(during) then \(end)")
        #expect(end == 332_354_401)
    }

    @Test func aSecondCreateOfARetainedProfileSkipsTheDownload() {
        let env = FakeEnv(scenario: "no-colima"); defer { env.cleanup() }
        _ = env.colima("start", "-p", "work", "--activate=false")
        _ = env.colima("delete", "-p", "work", "--force")
        let r = Self.run(env, ["start", "-p", "work", "--activate=false"], extra: ["FAKE_COLIMA_SPEED": "real", "FAKE_COLIMA_FIRST_CREATE": "30"])
        #expect(!r.chunks.map(\.1).joined().contains("downloading disk image"))
    }

    @Test func aScriptedFailureAtAStepLeavesTheHalfMadeProfile() {
        for (step, listed) in [("download", false), ("vm", true), ("docker", true)] {
            let env = FakeEnv(scenario: "no-colima"); defer { env.cleanup() }
            let extra = ["FAKE_COLIMA_FAIL": "start:error at step \(step)", "FAKE_COLIMA_FAIL_STEP": step, "FAKE_COLIMA_FIRST_CREATE": "1"]
            let r = env.colima("start", "-p", "work", "--activate=false", extra: extra)
            #expect(r.code == 1 && r.err.contains("error at step \(step)"), "\(step)")
            let list = env.colima("list", "--json").out
            #expect(list.contains("\"name\":\"work\"") == listed, "\(step): \(list)")
            #expect(FileManager.default.fileExists(atPath: env.dir + "/colima/work/colima.yaml"), "\(step): the profile folder stays")
            if listed {   // a retry meets the existing profile and finishes it
                #expect(list.contains("\"status\":\"Stopped\""))
                #expect(env.colima("start", "-p", "work", "--activate=false").code == 0)
            }
        }
    }

    @Test func listDelayHoldsTheListRead() {
        let env = FakeEnv(scenario: "busy-20"); defer { env.cleanup() }
        let t = Date()
        let r = env.colima("list", "--json", extra: ["FAKE_COLIMA_LIST_DELAY": "1.2"])
        #expect(r.code == 0 && Date().timeIntervalSince(t) >= 1.2)
    }
}
