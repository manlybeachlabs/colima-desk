import Testing
@testable import FeatureContainers

extension ContainersListTests {
    /// The Stats tab's menu command (it shared S59 with the Files commands before the Files tab moved to DeskFiles).
    @Test func S59_statsCommands() {
        #expect(StatsCommands.commands.map(\.id) == ["containers-stats-pause"])
    }
}
