import DeskKit
import Testing
@testable import DeskBackend

@Suite struct PullTrackerTests {
    func event(_ layer: String, _ status: String, _ current: Int64? = nil, _ total: Int64? = nil) -> PullProgress {
        PullProgress(layer: layer, status: status, currentBytes: current, totalBytes: total)
    }

    // b-rev-3-05: the overall fraction sums the layers and never goes back.
    @Test func images_engine_S24_pullFractionNeverGoesBack() {
        var tracker = PullTracker()
        var seen: [Double] = []
        for item in [event("a", "Downloading", 5, 10), event("a", "Downloading", 10, 10), event("a", "Extracting", 10, 10),
                     event("b", "Downloading", 1, 10), event("b", "Downloading", 10, 10)] {
            if let fraction = tracker.add(item).fraction { seen.append(fraction) }
        }
        #expect(seen == seen.sorted() && seen.last == 1)
        #expect(seen.allSatisfy { $0 <= 1 })
    }

    // b-rev-3-06: one operation line per layer and status, not one per byte event.
    @Test func images_engine_S25_pullLinesPerLayerStatus() {
        var tracker = PullTracker()
        var lines: [String] = []
        for i in 1...1000 { if let line = tracker.add(event("a", "Downloading", Int64(i), 1000)).line { lines.append(line) } }
        if let line = tracker.add(event("a", "Extracting", 1000, 1000)).line { lines.append(line) }
        #expect(lines == ["a: Downloading", "a: Extracting"])
    }
}
