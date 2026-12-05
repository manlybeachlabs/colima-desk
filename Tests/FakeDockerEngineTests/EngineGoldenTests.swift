import Foundation
import Testing
@testable import FakeDockerEngine

/// Every JSON endpoint answers in the Engine API 1.47 shape; golden files live in Golden/.
@Suite(.timeLimit(.minutes(1))) struct EngineGoldenTests {
    let engine: TestEngine
    init() throws { engine = try TestEngine(.compose3, machine: MachineInfo(profile: "default", cpus: 4, memory: 6_442_450_944)) }

    var webID: String { (engine.world.containers.first { $0.name == "shop-web-1" })!.id }

    @Test func ping() {
        let r = engine.get("/_ping")
        #expect(r.status == 200 && r.text == "OK")
        #expect(r.headers["api-version"] == "1.47")
        #expect(r.headers["ostype"] == "linux")
        let head = RawClient.request(engine.socket, "HEAD", "/_ping")
        #expect(head.status == 200)
    }

    @Test func version() { expectGolden("version", engine.get("/version")) }
    @Test func info() { expectGolden("info", engine.get("/v1.47/info")) }
    @Test func containersAll() { expectGolden("containers-json", engine.get("/v1.47/containers/json?all=1")) }
    @Test func containerInspect() { expectGolden("container-inspect", engine.get("/v1.47/containers/\(webID)/json")) }
    @Test func images() { expectGolden("images-json", engine.get("/v1.47/images/json")) }
    @Test func volumes() { expectGolden("volumes", engine.get("/v1.47/volumes")) }
    @Test func networks() { expectGolden("networks", engine.get("/v1.47/networks")) }
    @Test func systemDF() { expectGolden("system-df", engine.get("/v1.47/system/df")) }
    @Test func statsOneShot() { expectGolden("stats-oneshot", engine.get("/v1.47/containers/\(webID)/stats?stream=false")) }

    /// b-rev-2-02: start of a paused container is a 409, unpause brings it back; pause needs a running one.
    @Test func pausedContainerNeedsUnpause() throws {
        let e = try TestEngine(.busy20)
        let paused = (e.world.containers.first { $0.state == "paused" })!.id
        let refused = e.post("/v1.47/containers/\(paused)/start")
        #expect(refused.status == 409 && refused.text.contains("cannot start a paused container, try unpause instead"))
        #expect(e.post("/v1.47/containers/\(paused)/unpause").status == 204)
        #expect(e.world.container(paused)?.state == "running")
        #expect(e.post("/v1.47/containers/\(paused)/unpause").status == 409)
        #expect(e.post("/v1.47/containers/\(paused)/pause").status == 204)
        let stopped = (e.world.containers.first { $0.state == "exited" })!.id
        #expect(e.post("/v1.47/containers/\(stopped)/pause").status == 409)
    }

    /// m3-rev-2-10: a signal that does not end a process (HUP) leaves the container running; KILL, TERM, INT and QUIT end it.
    @Test func killSignalsOnlyEndTheContainerWhenTheyEndAProcess() throws {
        let e = try TestEngine(.busy20)
        let id = (e.world.containers.first { $0.name == "shop-web-1" })!.id
        #expect(e.post("/v1.47/containers/\(id)/kill?signal=SIGHUP").status == 204)
        #expect(e.world.container(id)?.state == "running")
        #expect(e.post("/v1.47/containers/\(id)/kill?signal=1").status == 204)
        #expect(e.world.container(id)?.state == "running")
        #expect(e.post("/v1.47/containers/\(id)/kill?signal=SIGTERM").status == 204)
        #expect(e.world.container(id)?.state == "exited")
        #expect(e.post("/v1.47/containers/\(id)/start").status == 204)
        #expect(e.post("/v1.47/containers/\(id)/kill?signal=INT").status == 204)
        #expect(e.world.container(id)?.state == "exited")
    }

    /// b-rev-2-07: the engine lists newest first and Compose creates dependencies first, so the list shows web before db.
    @Test func listIsNewestFirstAndShopMembersDifferInCreationTime() throws {
        let e = try TestEngine(.busy20)
        let list = (e.get("/v1.47/containers/json?all=1").json as? [[String: Any]]) ?? []
        let shop = list.filter { (($0["Labels"] as? [String: String]) ?? [:])["com.docker.compose.project"] == "shop" }
        let services = shop.map { (($0["Labels"] as? [String: String]) ?? [:])["com.docker.compose.service"] ?? "" }
        #expect(services == ["web", "api", "worker", "migrate", "redis", "db"])
        let created = shop.compactMap { $0["Created"] as? Int }
        #expect(created == created.sorted(by: >) && Set(created).count == created.count)
        let web = shop[0]["Labels"] as? [String: String]
        #expect(web?["com.docker.compose.depends_on"] == "api:service_started:false")
    }

    /// b-rev-2-11: the stats of a container that is not running carry no counters, as the engine answers.
    @Test func statsOfAStoppedContainerAreEmpty() throws {
        let e = try TestEngine(.busy20)
        let stopped = (e.world.containers.first { $0.state == "exited" })!.id
        let sample = e.get("/v1.47/containers/\(stopped)/stats?stream=false").json as? [String: Any]
        #expect((sample?["memory_stats"] as? [String: Any])?.isEmpty == true)
        #expect(sample?["networks"] == nil)
        #expect(sample?["blkio_stats"] is [String: Any])
        #expect(((sample?["blkio_stats"] as? [String: Any])?["io_service_bytes_recursive"]) is NSNull)
    }

    @Test func containerLifecycleAnswers() {
        let webID = self.webID
        #expect(engine.post("/v1.47/containers/\(webID)/stop").status == 204)
        #expect(engine.post("/v1.47/containers/\(webID)/stop").status == 304)
        #expect(engine.post("/v1.47/containers/\(webID)/start").status == 204)
        #expect(engine.post("/v1.47/containers/\(webID)/start").status == 304)
        #expect(engine.post("/v1.47/containers/\(webID)/restart").status == 204)
        expectGolden("container-not-found", engine.get("/v1.47/containers/nope/json"), status: 404)
        expectGolden("container-remove-running", engine.delete("/v1.47/containers/\(webID)"), status: 409)
        #expect(engine.post("/v1.47/containers/\(webID)/kill").status == 204)
        #expect(engine.post("/v1.47/containers/\(webID)/kill").status == 409)
        #expect(engine.delete("/v1.47/containers/\(webID)").status == 204)
        #expect(engine.get("/v1.47/containers/\(webID)/json").status == 404)
    }

    @Test func containerCreate() {
        let r = engine.post("/v1.47/containers/create?name=made", ["Image": "nginx:1.27", "Cmd": ["nginx"], "Labels": ["a": "b"],
                                                                    "HostConfig": ["PortBindings": ["80/tcp": [["HostPort": "9000"]]]]])
        expectGolden("container-create", r, status: 201)
        let list = engine.get("/v1.47/containers/json?all=1&filters=" + #"{"name":["made"]}"#.addingPercentEncoding(withAllowedCharacters: .alphanumerics)!)
        #expect((list.json as? [[String: Any]])?.count == 1)
        #expect(engine.post("/v1.47/containers/create?name=made", ["Image": "nginx:1.27"]).status == 409)
        #expect(engine.post("/v1.47/containers/create", ["Image": "missing:1"]).status == 404)
    }

    @Test func imageEndpoints() {
        let pull = engine.post("/v1.47/images/create?fromImage=redis&tag=7-alpine")
        #expect(pull.status == 200)
        let lines = pull.text.split(whereSeparator: \.isNewline).compactMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [String: Any] }
        #expect(lines.first?["status"] as? String == "Pulling from library/redis")
        #expect(lines.contains { ($0["status"] as? String) == "Downloading" && $0["progressDetail"] != nil })
        #expect((lines.last?["status"] as? String)?.hasPrefix("Status: Downloaded newer image") == true)
        #expect(engine.world.images.contains { $0.tags == ["redis:7-alpine"] })
        expectGolden("pull-missing", engine.post("/v1.47/images/create?fromImage=doesnotexist/x&tag=1"), status: 404)
        let flaky = engine.post("/v1.47/images/create?fromImage=flaky&tag=1")
        #expect(flaky.text.contains("\"error\":\"unexpected EOF\""))
        expectGolden("image-in-use", engine.delete("/v1.47/images/nginx:1.27"), status: 409)
        expectGolden("image-delete", engine.delete("/v1.47/images/redis:7-alpine"))
        #expect(engine.delete("/v1.47/images/redis:7-alpine").status == 404)
        expectGolden("images-prune", engine.post("/v1.47/images/prune"))
    }

    @Test func volumeEndpoints() {
        expectGolden("volume-create", engine.post("/v1.47/volumes/create", ["Name": "scratch", "Labels": ["k": "v"]]), status: 201)
        #expect(engine.get("/v1.47/volumes").json is [String: Any])
        expectGolden("volume-in-use", engine.delete("/v1.47/volumes/shop_db-data"), status: 409)
        #expect(engine.delete("/v1.47/volumes/scratch").status == 204)
        #expect(engine.delete("/v1.47/volumes/scratch").status == 404)
        _ = engine.post("/v1.47/volumes/create", ["Name": "again"])
        expectGolden("volumes-prune", engine.post("/v1.47/volumes/prune?filters=" + #"{"all":["true"]}"#.addingPercentEncoding(withAllowedCharacters: .alphanumerics)!))
    }

    @Test func networkEndpoints() {
        expectGolden("network-create", engine.post("/v1.47/networks/create", ["Name": "backend", "Driver": "bridge"]), status: 201)
        #expect(engine.post("/v1.47/networks/create", ["Name": "backend"]).status == 409)
        expectGolden("network-predefined", engine.delete("/v1.47/networks/bridge"), status: 403)
        #expect(engine.delete("/v1.47/networks/backend").status == 204)
        #expect(engine.delete("/v1.47/networks/backend").status == 404)
        _ = engine.post("/v1.47/networks/create", ["Name": "tmp"])
        expectGolden("networks-prune", engine.post("/v1.47/networks/prune"))
    }

    @Test func containersPrune() {
        _ = engine.post("/v1.47/containers/\(webID)/stop")
        expectGolden("containers-prune", engine.post("/v1.47/containers/prune"))
    }

    @Test func unknownEndpointAnswers404() {
        expectGolden("not-found", engine.get("/v1.47/nothing"), status: 404)
    }

    @Test func busy20SeedHasTheCountsOfTheFakeWorld() throws {
        let busy = try TestEngine(.busy20)
        #expect(busy.world.containers.count == 20)
        #expect(busy.world.images.count == 12)
        #expect(busy.world.volumes.count == 6)
        #expect(busy.world.networks.count == 4)
        let projects = Set(busy.world.containers.compactMap { $0.labels["com.docker.compose.project"] })
        #expect(projects == ["shop", "blog", "metrics"])
        #expect(busy.world.containers.filter { $0.labels.isEmpty }.count == 6)
    }

    @Test func errorScenarioFailsEveryCallButPing() throws {
        let broken = try TestEngine(.error)
        #expect(broken.get("/_ping").status == 200)
        #expect(broken.get("/v1.47/containers/json").status == 500)
        #expect(broken.get("/v1.47/info").status == 500)
    }

    @Test func emptyScenarioIsEmpty() throws {
        let e = try TestEngine(.empty)
        #expect((e.get("/v1.47/containers/json?all=1").json as? [Any])?.isEmpty == true)
        #expect((e.get("/v1.47/images/json").json as? [Any])?.isEmpty == true)
    }
}
