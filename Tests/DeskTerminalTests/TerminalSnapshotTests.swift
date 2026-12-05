import CastleDesign
import DeskKit
import SwiftUI
import Testing
@testable import DeskTerminal

@MainActor
struct TerminalSnapshotTests {
    @Test func S18_longAndMany() {
        let ids = TerminalSurfaces.surfaces.map(\.id)
        #expect(ids.contains("terminal.long-line"))
        #expect(ids.contains("terminal.many-rows"))
        for s in TerminalSurfaces.surfaces where s.id == "terminal.long-line" || s.id == "terminal.many-rows" {
            let renderer = ImageRenderer(content: s.make().frame(width: s.width, height: s.height))
            #expect(renderer.nsImage != nil, "\(s.id) renders")
        }
    }

    @Test func S19_idsPresent() {
        // every control id of the spec is written in the view source, and every surface renders in light and dark
        let expected = ["terminal-view", "terminal-status", "terminal-reconnect", "terminal-copy", "terminal-paste", "terminal-clear",
                        "terminal-font-bigger", "terminal-font-smaller", "terminal-font-reset"]
        let source = try? String(contentsOfFile: #filePath.replacingOccurrences(of: "Tests/DeskTerminalTests/TerminalSnapshotTests.swift", with: "Sources/DeskTerminal/TerminalPaneView.swift"), encoding: .utf8)
        for id in expected { #expect(source?.contains("\"\(id)\"") == true, "\(id)") }
        #expect(TerminalCommands.commands.count == 5)
        for s in TerminalSurfaces.surfaces {
            for scheme in [ColorScheme.light, .dark] {
                let renderer = ImageRenderer(content: s.make().environment(\.colorScheme, scheme).frame(width: s.width, height: s.height))
                #expect(renderer.nsImage != nil, "\(s.id) \(scheme)")
            }
        }
    }
}
