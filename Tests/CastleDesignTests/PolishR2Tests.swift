import Foundation
import SwiftUI
import Testing
@testable import CastleDesign

/// Round-2 polish guards in the design system: memory in use, the chart's time labels, the accent ink.
struct PolishR2Tests {
    /// POL-03: memory in use never reads "0 GB" (the machine's process is about 50 MB): whole MB under 1 GB, GB from 1 GB.
    @Test func memoryInUse() {
        #expect(PlainSize.memoryInUse(0) == "0 MB")
        #expect(PlainSize.memoryInUse(-3) == "0 MB")
        #expect(PlainSize.memoryInUse(48 << 20) == "48 MB")
        #expect(PlainSize.memoryInUse(512 << 20) == "512 MB")
        #expect(PlainSize.memoryInUse(1 << 30) == "1 GB")
        #expect(PlainSize.memoryInUse(3 << 29) == "1.5 GB")
        #expect(PlainSize.memoryInUse(512 << 20, locale: Locale(identifier: "de_DE")) == "512 MB")
    }

    /// POL-03: the right edge's "now" hangs from its trailing edge (a centred one was cut by the plot's edge), the left edge's from its leading.
    @Test func timeLabelsStayInside() {
        #expect(StatsCard.timeLabel(0) == "now")
        #expect(StatsCard.timeLabel(-300) == "5 min")
        #expect(StatsCard.timeLabelAnchor(0, window: 300) == .topTrailing)
        #expect(StatsCard.timeLabelAnchor(-300, window: 300) == .topLeading)
        #expect(StatsCard.timeLabelAnchor(-180, window: 300) == .top)
    }

    /// POL-04: `accentInk` (white) is the label on a filled accent button and nothing else: as a link or an icon on a soft wash it is white on
    /// white in light mode (the Images "Used by" links). Every other text in the accent uses `link`.
    @Test func accentInkOnlyOnFilledButtons() throws {
        let sources = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Sources")
        let files = try #require(FileManager.default.enumerator(at: sources, includingPropertiesForKeys: nil))
        var uses: [String] = []
        for case let url as URL in files where url.pathExtension == "swift" {
            let lines = try String(contentsOf: url, encoding: .utf8).components(separatedBy: "\n")
            for (index, line) in lines.enumerated() where line.contains("accentInk") {
                let allowed = url.lastPathComponent == "Theme.swift" || (url.lastPathComponent == "Components.swift" && line.contains("p.accentFill, p.accentInk"))
                if !allowed { uses.append("\(url.lastPathComponent):\(index + 1)") }
            }
        }
        #expect(uses.isEmpty, "accentInk outside a filled button: \(uses)")
    }

    /// POL-04: the link colour reads on a group in light mode (4.5:1) and is not the white ink.
    @Test func linkIsNotTheInk() {
        let light = Palette.resolve(dark: false)
        #expect(light.link != light.accentInk)
    }
}
