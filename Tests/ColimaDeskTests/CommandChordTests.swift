import DeskKit
import FeatureContainers
import Testing
@testable import ColimaDesk

// Case ids: docs/test-cases-root.md.

struct CommandChordTests {
    /// m3-rev-2-06: on every page each command that has a key gets it. Two commands of a page on one chord (the second one listed would go
    /// without a key, as Download File did against Toggle Sidebar) fail here. "Find in Logs" shares Find's key by design: Find acts on the log.
    @Test func CASE_ROOT_10_everyKeyedCommandHasItsKeyOnItsPage() {
        let sharedByDesign: Set<String> = ["logs-find"]
        for page in Page.allCases {
            let keyed = RootCommands.keyed(on: page)
            for command in RootCommands.menuItems where RootCommands.isActive(command.id, on: page) && RootCommands.chord(command) != nil {
                guard !sharedByDesign.contains(command.id) else { continue }
                #expect(keyed.contains(command.id), "\(command.title) (\(command.id)) has no key on \(page): its chord is taken")
            }
        }
    }

    /// m3-rev-2-06: the shell's own items (declared in the command list) never share a chord, and Toggle Sidebar is Control-Command-S (M51).
    @Test func CASE_ROOT_11_shellChordsAreUnique() {
        let chords = ShellCommandsChords.all
        #expect(Set(chords).count == chords.count)
        #expect(chords.contains("command+control+s"))
    }
}

private enum ShellCommandsChords {
    static var all: [String] { RootCommands.all.filter { $0.id.hasPrefix("shell-") }.compactMap(RootCommands.chord) }
}
