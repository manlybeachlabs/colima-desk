import Testing
@testable import FakeDockerEngine

@Test func fakeWorldSeeds() {
    #expect(FakeWorld(scenario: .busy20).containers.count == 20)
}
