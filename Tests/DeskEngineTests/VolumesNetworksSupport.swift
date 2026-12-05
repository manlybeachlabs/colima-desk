import DeskKit
import Foundation
import Synchronization
@testable import DeskEngine

/// An in-memory engine: answers by `METHOD /path` (version prefix cut), records every request.
final class VolNetScriptedEngine: ByteStreamTransport, Sendable {
    struct Answer { var status: Int; var body: String }
    private let answers: Mutex<[String: Answer]>
    private let log = Mutex<[String]>([])

    init(_ answers: [String: Answer]) { self.answers = Mutex(answers) }

    var requests: [String] { log.withLock { $0 } }
    var engine: DockerEngine { DockerEngine(transport: self) }

    func connect() async throws -> any ByteStreamConnection { Connection(owner: self) }

    final class Connection: ByteStreamConnection, Sendable {
        let owner: VolNetScriptedEngine
        let reply = Mutex<[UInt8]?>(nil)
        init(owner: VolNetScriptedEngine) { self.owner = owner }
        func send(_ bytes: [UInt8]) async throws {
            let text = String(decoding: bytes, as: UTF8.self)
            let line = text.split(separator: "\r\n").first.map(String.init) ?? ""
            let parts = line.split(separator: " ")
            var target = String(parts[1])
            if let slash = target.range(of: #"^/v\d+\.\d+"#, options: .regularExpression) { target.removeSubrange(slash) }
            let key = "\(parts[0]) \(target)"
            if key != "GET /version" { owner.log.withLock { $0.append(key) } }
            let answer = key == "GET /version" ? Answer(status: 200, body: #"{"ApiVersion":"1.44","MinAPIVersion":"1.24"}"#)
                : owner.answers.withLock { $0[key] } ?? Answer(status: 404, body: #"{"message":"no scripted answer for \#(key)"}"#)
            let reason = answer.status == 200 ? "OK" : "Status"
            let data = "HTTP/1.1 \(answer.status) \(reason)\r\nContent-Type: application/json\r\nContent-Length: \(answer.body.utf8.count)\r\n\r\n\(answer.body)"
            reply.withLock { $0 = Array(data.utf8) }
        }
        func receive() async throws -> [UInt8]? { reply.withLock { value in defer { value = nil }; return value } }
        func close() {}
    }
}

/// Recorded Engine output (Docker 27): the goldens of the volume and network calls.
enum VolNetGolden {
    static let volumes = #"""
    {"Volumes":[
     {"CreatedAt":"2026-11-02T08:15:30Z","Driver":"local","Labels":{"com.docker.compose.project":"shop"},"Mountpoint":"/var/lib/docker/volumes/shop_db/_data","Name":"shop_db","Scope":"local"},
     {"CreatedAt":"2026-11-03T10:00:00.123456789Z","Driver":"local","Labels":null,"Mountpoint":"/var/lib/docker/volumes/cache/_data","Name":"cache","Scope":"local"},
     {"CreatedAt":"2026-11-03T10:00:00Z","Driver":"local","Labels":{},"Mountpoint":"/var/lib/docker/volumes/odd name+x/_data","Name":"odd name+x","Scope":"local"}],
     "Warnings":null}
    """#
    static let df = #"""
    {"LayersSize":0,"Images":[],"Containers":[],"BuildCache":[],"Volumes":[
     {"Name":"shop_db","Driver":"local","UsageData":{"RefCount":2,"Size":52428800}},
     {"Name":"cache","Driver":"local","UsageData":{"RefCount":0,"Size":-1}},
     {"Name":"odd name+x","Driver":"local","UsageData":{"RefCount":0,"Size":0}}]}
    """#
    static let containers = #"""
    [{"Id":"aaa111aaa111aaa111","Names":["/shop-db-1"],"Mounts":[{"Type":"volume","Name":"shop_db","Destination":"/var/lib/postgresql"},{"Type":"bind","Source":"/tmp","Destination":"/t"}]},
     {"Id":"bbb222bbb222bbb222","Names":["/shop-backup"],"Mounts":[{"Type":"volume","Name":"shop_db","Destination":"/backup"}]},
     {"Id":"ccc333ccc333ccc333","Names":["/web"],"Mounts":[]}]
    """#
    static let networkList = #"""
    [{"Name":"bridge","Id":"b1b1b1b1b1b1","Created":"2026-10-01T00:00:00.000000000Z","Scope":"local","Driver":"bridge","Internal":false,"IPAM":{"Driver":"default","Config":[{"Subnet":"172.17.0.0/16","Gateway":"172.17.0.1"}]},"Containers":{},"Labels":{}},
     {"Name":"shop_default","Id":"c2c2c2c2c2c2","Created":"2026-11-02T08:15:30.5Z","Scope":"local","Driver":"bridge","Internal":false,"IPAM":{"Driver":"default","Config":[{"Subnet":"fd00::/64"},{"Subnet":"172.20.0.0/16","Gateway":"172.20.0.1"}]},"Containers":{},"Labels":{"com.docker.compose.project":"shop"}}]
    """#
    static let bridge = #"""
    {"Name":"bridge","Id":"b1b1b1b1b1b1","Created":"2026-10-01T00:00:00.000000000Z","Scope":"local","Driver":"bridge","Internal":false,"IPAM":{"Driver":"default","Config":[{"Subnet":"172.17.0.0/16","Gateway":"172.17.0.1"}]},"Containers":{},"Labels":{}}
    """#
    static let shop = #"""
    {"Name":"shop_default","Id":"c2c2c2c2c2c2","Created":"2026-11-02T08:15:30.5Z","Scope":"local","Driver":"bridge","Internal":false,"IPAM":{"Driver":"default","Config":[{"Subnet":"fd00::/64"},{"Subnet":"172.20.0.0/16","Gateway":"172.20.0.1"}]},"Containers":{"aaa":{"Name":"shop-web-1"},"bbb":{"Name":"shop-db-1"}},"Labels":{"com.docker.compose.project":"shop"}}
    """#
}
