import DeskKit
import Foundation
import Testing
@testable import DeskEngine

@Suite struct VolumesEngineTests {
    func listScript() -> VolNetScriptedEngine {
        VolNetScriptedEngine(["GET /volumes": .init(status: 200, body: VolNetGolden.volumes),
                        "GET /system/df?type=volume": .init(status: 200, body: VolNetGolden.df),
                        "GET /containers/json?all=true": .init(status: 200, body: VolNetGolden.containers)])
    }

    @Test func S01_listWithSizesAndUsers() async throws {
        let volumes = try await DockerVolumes(engine: listScript().engine).volumes()
        #expect(volumes.map(\.name) == ["cache", "odd name+x", "shop_db"])
        let db = try #require(volumes.first { $0.name == "shop_db" })
        #expect(db.sizeBytes == 52_428_800)
        #expect(db.usedBy == ["shop-backup", "shop-db-1"])
        #expect(db.composeProject == "shop")
        #expect(db.driver == "local")
        #expect(db.created == Date(timeIntervalSince1970: 1_793_607_330))
    }

    @Test func S02_sizeUnknown() async throws {
        let volumes = try await DockerVolumes(engine: listScript().engine).volumes()
        let cache = try #require(volumes.first { $0.name == "cache" })
        #expect(cache.sizeBytes == nil)
        #expect(cache.usedBy.isEmpty)
        #expect(volumes.first { $0.name == "odd name+x" }?.sizeBytes == 0)
    }

    @Test func S03_create() async throws {
        let script = VolNetScriptedEngine(["POST /volumes/create": .init(status: 201, body: #"{"CreatedAt":"2026-12-05T01:00:00Z","Driver":"local","Labels":null,"Mountpoint":"/var/lib/docker/volumes/data/_data","Name":"data","Scope":"local"}"#)])
        let volume = try await DockerVolumes(engine: script.engine).createVolume("data")
        #expect(volume.name == "data")
        #expect(volume.usedBy.isEmpty)
        #expect(script.requests == ["POST /volumes/create"])
    }

    @Test func S04_remove() async throws {
        let script = VolNetScriptedEngine(["DELETE /volumes/data": .init(status: 204, body: "")])
        try await DockerVolumes(engine: script.engine).removeVolume("data", force: false)
        #expect(script.requests == ["DELETE /volumes/data"])
        let forced = VolNetScriptedEngine(["DELETE /volumes/data?force=true": .init(status: 204, body: "")])
        try await DockerVolumes(engine: forced.engine).removeVolume("data", force: true)
        #expect(forced.requests == ["DELETE /volumes/data?force=true"])
    }

    @Test func S05_removeInUse() async throws {
        let script = VolNetScriptedEngine(["DELETE /volumes/shop_db": .init(status: 409, body: #"{"message":"remove shop_db: volume is in use - [aaa]"}"#)])
        let error = await #expect(throws: DeskError.self) { try await DockerVolumes(engine: script.engine).removeVolume("shop_db", force: false) }
        #expect(error?.code == .inUse)
    }

    @Test func S06_removeMissing() async throws {
        let script = VolNetScriptedEngine(["DELETE /volumes/nope": .init(status: 404, body: #"{"message":"get nope: no such volume"}"#)])
        let error = await #expect(throws: DeskError.self) { try await DockerVolumes(engine: script.engine).removeVolume("nope", force: false) }
        #expect(error?.code == .volumeNotFound)
    }

    @Test func S07_prune() async throws {
        let script = VolNetScriptedEngine(["POST /volumes/prune?filters=%7B%22all%22%3A%5B%22true%22%5D%7D": .init(status: 200, body: #"{"VolumesDeleted":["cache","old"],"SpaceReclaimed":2048}"#)])
        let result = try await DockerVolumes(engine: script.engine).pruneVolumes()
        #expect(result == PruneResult(deleted: ["cache", "old"], reclaimedBytes: 2048))
        // b-rev-3-01: since API 1.42 the engine keeps named volumes unless `all` is true.
        #expect(script.requests == ["POST /volumes/prune?filters=%7B%22all%22%3A%5B%22true%22%5D%7D"])
        let none = VolNetScriptedEngine(["POST /volumes/prune?filters=%7B%22all%22%3A%5B%22true%22%5D%7D": .init(status: 200, body: #"{"VolumesDeleted":null,"SpaceReclaimed":0}"#)])
        #expect(try await DockerVolumes(engine: none.engine).pruneVolumes() == PruneResult())
    }

    @Test func S19_escaping() async throws {
        let script = VolNetScriptedEngine(["DELETE /volumes/odd%20name+x": .init(status: 204, body: "")])
        try await DockerVolumes(engine: script.engine).removeVolume("odd name+x", force: false)
        #expect(script.requests == ["DELETE /volumes/odd%20name+x"])
    }

    // b-rev-3-10: errors say what is meant and what to do.
    @Test func S20_removeInUseNamesContainers() async throws {
        let script = VolNetScriptedEngine(["DELETE /volumes/shop_db": .init(status: 409, body: #"{"message":"remove shop_db: volume is in use - [0ea020b3aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa]"}"#),
                                           "GET /containers/json?all=true": .init(status: 200, body: VolNetGolden.containers)])
        let error = await #expect(throws: DeskError.self) { try await DockerVolumes(engine: script.engine).removeVolume("shop_db", force: false) }
        #expect(error?.code == .inUse)
        #expect(error?.message == "Volume shop_db is in use by shop-backup, shop-db-1")
        #expect(error?.recovery?.contains("--force") == true)
    }

    @Test func S21_removeMissingHasHint() async throws {
        let script = VolNetScriptedEngine(["DELETE /volumes/nope": .init(status: 404, body: #"{"message":"get nope: no such volume"}"#)])
        let error = await #expect(throws: DeskError.self) { try await DockerVolumes(engine: script.engine).removeVolume("nope", force: false) }
        #expect(error?.message == "Volume nope not found" && error?.recovery == "Check the name in the list of volumes")
    }
}
