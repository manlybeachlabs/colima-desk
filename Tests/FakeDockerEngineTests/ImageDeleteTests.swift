import Foundation
import Testing
@testable import FakeDockerEngine

/// b-rev-3-03: like dockerd, deleting by id an image that has several tags needs force.
@Suite(.timeLimit(.minutes(1))) struct ImageDeleteTests {
    @Test func images_engine_S21_fakeRefusesIdDeleteOfMultiTagImage() throws {
        let world = FakeWorld(scenario: .empty)
        let id = "sha256:" + FakeUtil.hash("multi-tag-test")
        world.images.append(FakeImage(id: id, tags: ["extra/one:1", "extra/tag:1"], digests: [], created: Date(), size: 1 << 20))
        let index = world.images.count - 1
        let refused = world.removeImage(id, force: false)
        guard case .fail(let status, let message) = refused else { Issue.record("expected a refusal"); return }
        #expect(status == 409 && message.contains("referenced in multiple repositories"))
        // By tag it only untags, and forced by id it deletes.
        guard case .ok = world.removeImage("extra/tag:1", force: false) else { Issue.record("untag failed"); return }
        world.images[index].tags.append("extra/tag:2")
        guard case .ok = world.removeImage(id, force: true) else { Issue.record("forced delete failed"); return }
        #expect(!world.images.contains { $0.id == id })
    }
}
