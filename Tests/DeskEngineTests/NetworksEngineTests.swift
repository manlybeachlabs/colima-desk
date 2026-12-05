import DeskKit
import Foundation
import Testing
@testable import DeskEngine

@Suite struct NetworksEngineTests {
    func script(extra: [String: VolNetScriptedEngine.Answer] = [:]) -> VolNetScriptedEngine {
        VolNetScriptedEngine(["GET /networks": .init(status: 200, body: VolNetGolden.networkList),
                        "GET /networks/b1b1b1b1b1b1": .init(status: 200, body: VolNetGolden.bridge),
                        "GET /networks/c2c2c2c2c2c2": .init(status: 200, body: VolNetGolden.shop),
                        "GET /networks/bridge": .init(status: 200, body: VolNetGolden.bridge),
                        "GET /networks/shop_default": .init(status: 200, body: VolNetGolden.shop),
                        "GET /networks/nope": .init(status: 404, body: #"{"message":"network nope not found"}"#)]
            .merging(extra) { $1 })
    }

    @Test func S08_list() async throws {
        let networks = try await DockerNetworks(engine: script().engine).networks()
        #expect(networks.map(\.name) == ["bridge", "shop_default"])
        let shop = networks[1]
        #expect(shop.id == "c2c2c2c2c2c2")
        #expect(shop.subnet == "172.20.0.0/16")
        #expect(shop.gateway == "172.20.0.1")
        #expect(shop.containers == ["shop-db-1", "shop-web-1"])
        #expect(shop.scope == "local")
        #expect(networks[0].isBuiltIn)
    }

    @Test func S09_inspect() async throws {
        let adapter = DockerNetworks(engine: script().engine)
        #expect(try await adapter.inspect("shop_default").id == "c2c2c2c2c2c2")
        let error = await #expect(throws: DeskError.self) { try await adapter.inspect("nope") }
        #expect(error?.code == .networkNotFound)
    }

    @Test func S10_create() async throws {
        let engine = script(extra: ["POST /networks/create": .init(status: 201, body: #"{"Id":"c2c2c2c2c2c2","Warning":""}"#)])
        let network = try await DockerNetworks(engine: engine.engine).createNetwork("shop_default", driver: "bridge")
        #expect(network.name == "shop_default")
        #expect(engine.requests == ["POST /networks/create", "GET /networks/c2c2c2c2c2c2"])
    }

    @Test func S11_remove() async throws {
        let engine = script(extra: ["DELETE /networks/c2c2c2c2c2c2": .init(status: 204, body: "")])
        try await DockerNetworks(engine: engine.engine).removeNetwork("shop_default")
        #expect(engine.requests.last == "DELETE /networks/c2c2c2c2c2c2")
    }

    @Test func S12_builtInRefused() async throws {
        let engine = script()
        let error = await #expect(throws: DeskError.self) { try await DockerNetworks(engine: engine.engine).removeNetwork("bridge") }
        #expect(error?.code == .invalidInput)
        #expect(!engine.requests.contains { $0.hasPrefix("DELETE") })
    }

    @Test func S13_inUse() async throws {
        let engine = script(extra: ["DELETE /networks/c2c2c2c2c2c2": .init(status: 403, body: #"{"message":"error while removing network: network shop_default has active endpoints"}"#)])
        let error = await #expect(throws: DeskError.self) { try await DockerNetworks(engine: engine.engine).removeNetwork("shop_default") }
        #expect(error?.code == .inUse)
    }

    @Test func S14_prune() async throws {
        let engine = script(extra: ["POST /networks/prune": .init(status: 200, body: #"{"NetworksDeleted":["old_net"]}"#)])
        #expect(try await DockerNetworks(engine: engine.engine).pruneNetworks() == PruneResult(deleted: ["old_net"], reclaimedBytes: 0))
    }

    @Test func S22_notFoundHasHint() async throws {
        let error = await #expect(throws: DeskError.self) { try await DockerNetworks(engine: script().engine).inspect("nope") }
        #expect(error?.code == .networkNotFound && error?.message == "Network nope not found" && error?.recovery?.contains("networks ls") == true)
    }

    // b-rev-3-19: a built-in name is refused before anything reaches the engine.
    @Test func S23_builtInSendsNothing() async throws {
        let engine = VolNetScriptedEngine([:])
        let error = await #expect(throws: DeskError.self) { try await DockerNetworks(engine: engine.engine).removeNetwork("bridge") }
        #expect(error?.code == .invalidInput)
        #expect(engine.requests.isEmpty)
    }
}
