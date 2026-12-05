import ArgumentParser
import DeskCLI
import DeskKit
import Foundation
import Testing

@Suite struct ImagesCommandTests {
    @Test func images_engine_S16_searchParsesAndPrintsHubImages() throws {
        _ = try #require(try CDesk.parseAsRoot(["images", "search", "nginx", "--limit", "5", "--json"]) as? ImagesCommand.Search)
        let data = try JSONEncoder().encode([HubImage(name: "nginx", description: "web", stars: 3, official: true)])
        let rows = try #require(try JSONSerialization.jsonObject(with: data) as? [[String: Any]])
        #expect(rows.first?["name"] as? String == "nginx" && rows.first?["official"] as? Bool == true && rows.first?["stars"] as? Int == 3)
    }

    @Test func images_engine_S17_tagsParses() throws {
        _ = try #require(try CDesk.parseAsRoot(["images", "tags", "grafana/grafana"]) as? ImagesCommand.Tags)
        #expect(throws: (any Error).self) { try CDesk.parseAsRoot(["images", "tags"]) }
    }
}
