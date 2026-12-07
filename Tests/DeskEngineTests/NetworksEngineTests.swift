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

    // m3-rev-3-05: the refusal names the containers; the engine's text with its 64-character id is not shown.
    @Test func volumes_networks_engine_S27_inUseNamesTheContainers() async throws {
        let engine = script(extra: ["DELETE /networks/c2c2c2c2c2c2": .init(status: 403, body: #"{"message":"error while removing network: network shop_default id c2c2c2c2c2c2aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa has active endpoints"}"#)])
        let error = await #expect(throws: DeskError.self) { try await DockerNetworks(engine: engine.engine).removeNetwork("shop_default") }
        #expect(error?.code == .inUse)
        #expect(error?.message == "Network shop_default is in use by shop-db-1, shop-web-1")
        #expect(error?.message.contains("active endpoints") == false)
    }

    @Test func volumes_networks_engine_S28_inUseSentenceCutsLongLists() {
        #expect(DockerNetworks.inUseSentence("n", users: ["a", "b", "c", "d", "e"]) == "Network n is in use by a, b, c and 2 more")
        #expect(DockerNetworks.inUseSentence("n", users: []) == "Network n is in use by a container")
    }

    // m3-rev-3-08: natural order, as Images and Volumes.
    @Test func volumes_networks_engine_S29_naturalOrder() async throws {
        let names = ["bulk-net-10", "bulk-net-2", "bulk-net-1"]
        var extra: [String: VolNetScriptedEngine.Answer] = [:]
        let list = names.enumerated().map { #"{"Id":"id\#($0.offset)","Name":"\#($0.element)","Driver":"bridge","Scope":"local","Containers":{}}"# }.joined(separator: ",")
        extra["GET /networks"] = .init(status: 200, body: "[\(list)]")
        for (i, name) in names.enumerated() {
            extra["GET /networks/id\(i)"] = .init(status: 200, body: #"{"Id":"id\#(i)","Name":"\#(name)","Driver":"bridge","Scope":"local","Containers":{}}"#)
        }
        let networks = try await DockerNetworks(engine: script(extra: extra).engine).networks()
        #expect(networks.map(\.name) == ["bulk-net-1", "bulk-net-2", "bulk-net-10"])
    }

    @Test func S14_prune() async throws {
        let engine = script(extra: ["POST /networks/prune": .init(status: 200, body: #"{"NetworksDeleted":["old_net"]}"#)])
        #expect(try await DockerNetworks(engine: engine.engine).pruneNetworks() == PruneResult(deleted: ["old_net"], reclaimedBytes: 0))
    }

    @Test func S22_notFoundHasHint() async throws {
        let error = await #expect(throws: DeskError.self) { try await DockerNetworks(engine: script().engine).inspect("nope") }
        #expect(error?.code == .networkNotFound && error?.message == "Network nope not found" && error?.recovery == "Check the name in the list of networks")
    }

    // b-rev-3-19: a built-in name is refused before anything reaches the engine.
    @Test func S23_builtInSendsNothing() async throws {
        let engine = VolNetScriptedEngine([:])
        let error = await #expect(throws: DeskError.self) { try await DockerNetworks(engine: engine.engine).removeNetwork("bridge") }
        #expect(error?.code == .invalidInput)
        #expect(engine.requests.isEmpty)
    }
}
