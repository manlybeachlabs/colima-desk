import Foundation
import Testing
@testable import FakeDockerEngine

/// The fake engine keeps every New Container and New Network field (r5-10, M53).
@Suite(.timeLimit(.minutes(1))) struct NewContainerEngineTests {
    let engine: TestEngine
    init() throws { engine = try TestEngine(.busy20, machine: MachineInfo(profile: "default", cpus: 4, memory: 6_442_450_944)) }

    func inspect(_ id: String) -> [String: Any] { engine.get("/v1.47/containers/\(id)/json").json as? [String: Any] ?? [:] }

    @Test func createKeepsEveryField() {
        let body: [String: Any] = [
            "Image": "nginx:1.27", "Env": ["A=1"], "Cmd": ["nginx", "-g", "daemon off;"], "Entrypoint": ["/docker-entrypoint.sh"], "WorkingDir": "/srv",
            "ExposedPorts": ["80/tcp": [String: String]()],
            "HostConfig": ["AutoRemove": false, "Privileged": true, "RestartPolicy": ["Name": "unless-stopped"],
                           "PortBindings": ["80/tcp": [["HostPort": "8088"]]], "Binds": ["web-data:/data"]] as [String: Any],
        ]
        let created = engine.post("/v1.47/containers/create?name=new-web&platform=linux/amd64", body)
        #expect(created.status == 201)
        let id = (created.json as? [String: Any])?["Id"] as? String ?? ""
        let json = inspect(id)
        let config = json["Config"] as? [String: Any] ?? [:]
        let host = json["HostConfig"] as? [String: Any] ?? [:]
        #expect(config["Entrypoint"] as? [String] == ["/docker-entrypoint.sh"])
        #expect(config["WorkingDir"] as? String == "/srv")
        #expect(host["Privileged"] as? Bool == true)
        #expect((host["RestartPolicy"] as? [String: Any])?["Name"] as? String == "unless-stopped")
        #expect(engine.world.locked { engine.world.containers.first { $0.id == id }?.platform } == "linux/amd64")
        #expect(engine.post("/v1.47/containers/\(id)/start").status == 204)
        let list = engine.get("/v1.47/containers/json").json as? [[String: Any]] ?? []
        let row = list.first { ($0["Id"] as? String) == id }
        #expect((row?["Ports"] as? [[String: Any]])?.first?["PublicPort"] as? Int == 8088)
    }

    @Test func autoRemoveDeletesOnStop() {
        let created = engine.post("/v1.47/containers/create?name=once", ["Image": "alpine:3.20", "HostConfig": ["AutoRemove": true]])
        let id = (created.json as? [String: Any])?["Id"] as? String ?? ""
        #expect(inspect(id)["HostConfig"].flatMap { ($0 as? [String: Any])?["AutoRemove"] as? Bool } == true)
        #expect(engine.post("/v1.47/containers/\(id)/start").status == 204)
        #expect(engine.post("/v1.47/containers/\(id)/stop").status == 204)
        #expect(engine.get("/v1.47/containers/\(id)/json").status == 404)
    }

    @Test func autoRemoveWithRestartIsRefused() {
        let r = engine.post("/v1.47/containers/create", ["Image": "alpine:3.20", "HostConfig": ["AutoRemove": true, "RestartPolicy": ["Name": "always"]]])
        #expect(r.status == 400)
    }

    @Test func takenNameIs409() {
        let r = engine.post("/v1.47/containers/create?name=docs", ["Image": "alpine:3.20"])
        #expect(r.status == 409)
    }

    @Test func imageInspectListsExposedPorts() {
        let json = engine.get("/v1.47/images/nginx:1.27/json").json as? [String: Any] ?? [:]
        let exposed = (json["Config"] as? [String: Any])?["ExposedPorts"] as? [String: Any] ?? [:]
        #expect(Set(exposed.keys) == ["80/tcp"])
    }

    @Test func networkKeepsSubnetAndIPv6() {
        let r = engine.post("/v1.47/networks/create", ["Name": "lab", "Driver": "bridge", "EnableIPv6": true, "IPAM": ["Config": [["Subnet": "172.30.30.0/24"]]]])
        #expect(r.status == 201)
        let json = engine.get("/v1.47/networks/lab").json as? [String: Any] ?? [:]
        #expect(json["EnableIPv6"] as? Bool == true)
        let config = (json["IPAM"] as? [String: Any])?["Config"] as? [[String: Any]]
        #expect(config?.first?["Subnet"] as? String == "172.30.30.0/24")
        #expect(config?.first?["Gateway"] as? String == "172.30.30.1")
        let again = engine.post("/v1.47/networks/create", ["Name": "lab2", "IPAM": ["Config": [["Subnet": "172.30.30.0/24"]]]])
        #expect(again.status == 403)
    }
}
