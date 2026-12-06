import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// volumes-networks-engine S31 to S34: New Network's body carries EnableIPv6 and the IPv4 subnet.
@Suite struct DockerNetworkCreateTests {
    static func json(_ spec: NetworkCreateSpec) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: JSONEncoder().encode(DockerNetworks.CreateBody(spec))) as? [String: Any] ?? [:]
    }

    @Test func S31_bodyWithIPv6AndSubnet() throws {
        let body = try Self.json(NetworkCreateSpec(name: "lab", ipv6: true, subnet: "172.30.30.0/24"))
        #expect(body["Name"] as? String == "lab")
        #expect(body["Driver"] as? String == "bridge")
        #expect(body["EnableIPv6"] as? Bool == true)
        let config = (body["IPAM"] as? [String: Any])?["Config"] as? [[String: String]]
        #expect(config == [["Subnet": "172.30.30.0/24"]])
    }

    @Test func S32_plainBodyLeavesIPAMToDocker() throws {
        let body = try Self.json(NetworkCreateSpec(name: "lab", driver: "macvlan"))
        #expect(Set(body.keys) == ["Name", "Driver", "EnableIPv6"])
        #expect(body["Driver"] as? String == "macvlan")
        #expect(body["EnableIPv6"] as? Bool == false)
    }

    @Test func S33_cidrCheck() {
        for good in ["172.30.30.0/24", "10.0.0.0/8", "0.0.0.0/0", "192.168.1.0/32"] { #expect(NetworkCreateSpec.isIPv4CIDR(good), "\(good)") }
        for bad in ["172.30.30.0", "172.30.30/24", "300.1.1.0/24", "1.2.3.4/33", "1.2.3.4/", "a.b.c.d/8", "1.2.3.4/2x", " 1.2.3.4/8", "fd00::/64"] {
            #expect(!NetworkCreateSpec.isIPv4CIDR(bad), "\(bad)")
        }
    }

    @Test func S34_createWithSpecPostsThenInspects() async throws {
        let engine = VolNetScriptedEngine(["POST /networks/create": .init(status: 201, body: #"{"Id":"c2c2c2c2c2c2","Warning":""}"#),
                                           "GET /networks/c2c2c2c2c2c2": .init(status: 200, body: VolNetGolden.shop)])
        let network = try await DockerNetworks(engine: engine.engine).createNetwork(NetworkCreateSpec(name: "shop_default", ipv6: true, subnet: "172.20.0.0/16"))
        #expect(network.subnet == "172.20.0.0/16")
        #expect(engine.requests == ["POST /networks/create", "GET /networks/c2c2c2c2c2c2"])
    }
}
