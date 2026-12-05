import DeskBackend
import DeskKit
import Foundation
import Testing

/// Engine facts and disk use decoded from recorded Docker Engine answers (backend-S19, MachinesClient.engineInfo and diskUsage).
@Suite struct EngineFactsTests {
    @Test
    func CASE_BKD_19_engineInfoFromInfoAndVersion() throws {
        let info = Data(#"{"ServerVersion":"27.3.1","OperatingSystem":"Ubuntu 24.04.1 LTS","KernelVersion":"6.8.0-49-generic","Containers":20,"ContainersRunning":14,"Images":12}"#.utf8)
        let version = Data(#"{"Version":"27.3.1","ApiVersion":"1.47"}"#.utf8)
        let facts = try EngineFacts.engineInfo(info: info, version: version)
        #expect(facts == EngineInfo(version: "27.3.1", apiVersion: "1.47", os: "Ubuntu 24.04.1 LTS", kernel: "6.8.0-49-generic", containers: 20, running: 14, images: 12))
    }

    @Test
    func CASE_BKD_19_diskUsageSumsAndReclaimable() throws {
        let df = Data("""
        {"LayersSize": 1000,
         "Images": [{"Size": 500, "Containers": 2}, {"Size": 300, "Containers": 0}],
         "Containers": [{"SizeRw": 10, "State": "running"}, {"SizeRw": 20, "State": "exited"}],
         "Volumes": [{"UsageData": {"Size": 100, "RefCount": 1}}, {"UsageData": {"Size": 50, "RefCount": 0}}, {"UsageData": {"Size": -1, "RefCount": -1}}],
         "BuildCache": [{"Size": 7, "InUse": false}, {"Size": 3, "InUse": true}]}
        """.utf8)
        let usage = try EngineFacts.diskUsage(df)
        #expect(usage == DiskUsage(imagesBytes: 800, containersBytes: 30, volumesBytes: 150, buildCacheBytes: 10, reclaimableBytes: 300 + 20 + 50 + 7))
    }
}
