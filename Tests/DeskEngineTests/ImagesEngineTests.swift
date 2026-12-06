import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// Scripted engine connection: answers by `METHOD /path-prefix`, records every request.
final class ScriptedHTTP: ImagesHTTP, @unchecked Sendable {
    struct Answer { var status: Int; var body: Data; var chunks: [Data]? = nil }
    private let lock = NSLock()
    private var answers: [(String, Answer)] = []
    private var _requests: [String] = []
    var terminated = false

    var requests: [String] { lock.withLock { _requests } }
    func on(_ key: String, _ status: Int = 200, golden: String? = nil, body: String = "", chunks: [Data]? = nil) {
        let data = golden.map { ImagesGolden.data($0) } ?? Data(body.utf8)
        lock.withLock { answers.append((key, Answer(status: status, body: data, chunks: chunks))) }
    }
    private func answer(_ method: String, _ target: String) throws -> Answer {
        let key = "\(method) \(target)"
        return try lock.withLock {
            _requests.append(key)
            guard let hit = answers.first(where: { key.hasPrefix($0.0) }) else { throw DeskError(.commandFailed, "unscripted \(key)") }
            return hit.1
        }
    }
    /// The deadline each request asked for (nil: the transport's default), by `METHOD target`.
    private var _timeouts: [String: Duration] = [:]
    var timeouts: [String: Duration] { lock.withLock { _timeouts } }
    func send(_ method: String, _ target: String) async throws -> (status: Int, body: Data) {
        let a = try answer(method, target)
        return (a.status, a.body)
    }
    func send(_ method: String, _ target: String, timeout: Duration?) async throws -> (status: Int, body: Data) {
        if let timeout { lock.withLock { _timeouts["\(method) \(target)"] = timeout } }
        return try await send(method, target)
    }
    func stream(_ method: String, _ target: String) async throws -> (status: Int, body: AsyncThrowingStream<Data, any Error>) {
        let a = try answer(method, target)
        let chunks = a.chunks ?? [a.body]
        return (a.status, AsyncThrowingStream { c in
            for chunk in chunks { c.yield(chunk) }
            c.finish()
        })
    }
}

enum ImagesGolden {
    static func data(_ name: String) -> Data {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("ImagesGolden/\(name)")
        return (try? Data(contentsOf: url)) ?? Data()
    }
}

struct ScriptedFetcher: HTTPSFetching {
    var status = 200
    var body = Data()
    var fail = false
    var seen = SeenURLs()
    final class SeenURLs: @unchecked Sendable { var urls: [URL] = [] }
    func data(from url: URL) async throws -> (Data, HTTPURLResponse) {
        seen.urls.append(url)
        if fail { throw URLError(.notConnectedToInternet) }
        return (body, HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: nil)!)
    }
}

func imagesEngine(_ http: ScriptedHTTP) -> DockerImages { DockerImages(http: http) }

func collect(_ stream: AsyncThrowingStream<PullProgress, any Error>) async throws -> [PullProgress] {
    var all: [PullProgress] = []
    for try await p in stream { all.append(p) }
    return all
}

@Suite struct ImagesEngineTests {
    func listed() async throws -> (DockerImages, ScriptedHTTP) {
        let http = ScriptedHTTP()
        http.on("GET /images/json", golden: "images-json.json")
        http.on("GET /containers/json", golden: "containers-json.json")
        return (imagesEngine(http), http)
    }

    @Test func images_engine_S01_listCountsContainers() async throws {
        let (engine, http) = try await listed()
        let images = try await engine.list()
        #expect(images.first { $0.tags.contains("nginx:1.27") }?.containers == 2)
        #expect(images.first { $0.tags == ["alpine:3.20"] }?.containers == 0)
        #expect(images.first { $0.tags.contains("nginx:1.27") }?.tags == ["nginx:1.27", "nginx:latest"])
        #expect(http.requests.contains("GET /containers/json?all=1"))
    }

    // m3-rev-3-03: the list call does not carry the architecture; the adapter leaves it empty instead of claiming "arm64" for every image.
    @Test func images_engine_S26_architectureNotInventedByList() async throws {
        let (engine, _) = try await listed()
        let images = try await engine.list()
        #expect(!images.isEmpty && images.allSatisfy { $0.architecture.isEmpty })
    }

    // Parity I3: the architecture comes from each image's inspect (the list does not carry it), once per image id; a failed inspect leaves
    // it empty. Its own image ids: the cache lives as long as the process.
    @Test func images_engine_S30_architectureFromInspectOnce() async throws {
        let http = ScriptedHTTP()
        let intel = "sha256:" + String(repeating: "e", count: 64), own = "sha256:" + String(repeating: "f", count: 64), broken = "sha256:" + String(repeating: "9", count: 64)
        http.on("GET /images/json", body: "[{\"Id\":\"\(intel)\",\"RepoTags\":[\"mysql:8.4\"],\"Created\":1,\"Size\":1},{\"Id\":\"\(own)\",\"RepoTags\":[\"redis:7\"],\"Created\":2,\"Size\":1},{\"Id\":\"\(broken)\",\"RepoTags\":[\"x:1\"],\"Created\":3,\"Size\":1}]")
        http.on("GET /containers/json", body: "[]")
        http.on("GET /images/\(intel)/json", body: "{\"Architecture\":\"amd64\"}")
        http.on("GET /images/\(own)/json", body: "{\"Architecture\":\"arm64\"}")
        http.on("GET /images/\(broken)/json", 404, body: "{\"message\":\"No such image\"}")
        let engine = imagesEngine(http)
        let images = try await engine.list()
        #expect(images.first { $0.id == intel }?.architecture == "amd64")
        #expect(images.first { $0.id == own }?.architecture == "arm64")
        #expect(images.first { $0.id == broken }?.architecture == "")
        _ = try await engine.list()
        #expect(http.requests.filter { $0 == "GET /images/\(intel)/json" }.count == 1)
        #expect(http.requests.filter { $0 == "GET /images/\(broken)/json" }.count == 2)
    }

    // Parity I1: a load answer names the loaded images; an error line inside the 200 answer throws in plain words.
    @Test func images_engine_S31_loadAnswer() throws {
        let body = Data("{\"stream\":\"Loaded image: redis:7\\n\"}\n{\"stream\":\"Loaded image ID: sha256:abc\\n\"}\n".utf8)
        #expect(try DockerImages.loaded(body) == ["redis:7", "sha256:abc"])
        let bad = Data("{\"errorDetail\":{\"message\":\"unexpected EOF\"},\"error\":\"unexpected EOF\"}\n".utf8)
        #expect(throws: DeskError.self) { try DockerImages.loaded(bad) }
        do { _ = try DockerImages.loaded(bad) } catch { #expect((error as? DeskError)?.message == "Docker could not load this file: unexpected EOF") }
    }

    // m3-rev-3-02: DESK_FAKE_HUB gives a catalogue that never reaches the network (D-029); offline fails like no network.
    @Test func images_engine_S27_fakeHubCanned() async throws {
        let catalog = FakeHubFetcher.catalog(environment: ["DESK_FAKE_HUB": "canned"])
        let found = try await catalog.search("postgr", limit: 8)
        #expect(found.map(\.name) == ["postgres", "bitnami/postgresql"])
        #expect(found.first?.isOfficial == true)
        let postgres = try #require(ImageReference("postgres"))
        let tags = try #require(try await catalog.tags(of: postgres))
        #expect(tags.map(\.name) == ["latest", "17", "16"] && tags[0].platforms.count == 2)
        let acme = try #require(ImageReference("acme/unknown"))
        let unknown = try #require(try await catalog.tags(of: acme))
        #expect(unknown.isEmpty)
    }

    @Test func images_engine_S28_fakeHubOffline() async throws {
        let catalog = FakeHubFetcher.catalog(environment: ["DESK_FAKE_HUB": "offline"])
        let error = await #expect(throws: DeskError.self) { _ = try await catalog.search("postgres", limit: 8) }
        #expect(error?.message.contains("not reachable") == true)
    }

    // m3-rev-3-14: a delete or a prune of a big image set gets a long deadline, not the 30 s of a list call.
    @Test func images_engine_S29_deleteAndPruneHaveLongDeadlines() async throws {
        let http = ScriptedHTTP()
        http.on("DELETE /images/", 200, body: "[]")
        http.on("POST /images/prune", 200, body: #"{"ImagesDeleted":[],"SpaceReclaimed":0}"#)
        try await imagesEngine(http).remove("alpine:3.20", force: false)
        _ = try await imagesEngine(http).prune(all: false)
        #expect(http.timeouts.count == 2)
        #expect(http.timeouts.values.allSatisfy { $0 >= .seconds(300) })
    }

    @Test func images_engine_S02_dangling() async throws {
        let (engine, _) = try await listed()
        let images = try await engine.list()
        let dangling = images.filter(\.isDangling)
        #expect(dangling.count == 2)
        #expect(dangling.allSatisfy { $0.tags.isEmpty })
    }

    @Test func images_engine_S03_newestFirst() async throws {
        let (engine, _) = try await listed()
        let dates = try await engine.list().map(\.created)
        #expect(dates == dates.sorted(by: >))
    }

    @Test func images_engine_S04_pullParameters() async throws {
        let http = ScriptedHTTP()
        http.on("POST /images/create", body: "")
        _ = try await collect(imagesEngine(http).pull("ghcr.io/owner/app:2.1"))
        _ = try await collect(imagesEngine(http).pull("nginx"))
        #expect(http.requests[0] == "POST /images/create?fromImage=ghcr.io%2Fowner%2Fapp&tag=2.1")
        #expect(http.requests[1] == "POST /images/create?fromImage=nginx&tag=latest")
    }

    @Test func images_engine_S05_pullLayers() async throws {
        let http = ScriptedHTTP()
        // Chunks split lines anywhere and end in CRLF, like the engine's.
        let text = String(decoding: ImagesGolden.data("pull-stream.ndjson"), as: UTF8.self).replacingOccurrences(of: "\n", with: "\r\n")
        let bytes = Array(text.utf8)
        let chunks = stride(from: 0, to: bytes.count, by: 37).map { Data(bytes[$0..<min($0 + 37, bytes.count)]) }
        http.on("POST /images/create", chunks: chunks)
        let lines = try await collect(imagesEngine(http).pull("redis:7"))
        #expect(lines.first == PullProgress(status: "Pulling from library/redis"))
        let layerA = lines.filter { $0.layer == "aaa111" }
        #expect(layerA.map(\.status) == ["Pulling fs layer", "Downloading", "Downloading", "Pull complete"])
        #expect(layerA[1].currentBytes == 1_048_576 && layerA[1].totalBytes == 4_194_304)
        #expect(Set(lines.compactMap(\.layer)) == ["aaa111", "bbb222"])
        #expect(lines.last?.status == "Status: Downloaded newer image for redis:7")
    }

    @Test func images_engine_S06_pullErrorInStream() async throws {
        let http = ScriptedHTTP()
        http.on("POST /images/create", golden: "pull-error.ndjson")
        do {
            _ = try await collect(imagesEngine(http).pull("nope"))
            Issue.record("expected an error")
        } catch let error as DeskError {
            #expect(error.code == .imageNotFound)
            #expect(error.message.contains("pull access denied"))
        }
    }

    @Test func images_engine_S07_pullCancel() async throws {
        final class Hang: ImagesHTTP, @unchecked Sendable {
            let closed = LockedFlag()
            func send(_ m: String, _ t: String) async throws -> (status: Int, body: Data) { (200, Data()) }
            func stream(_ m: String, _ t: String) async throws -> (status: Int, body: AsyncThrowingStream<Data, any Error>) {
                let flag = closed
                return (200, AsyncThrowingStream { c in
                    c.yield(Data("{\"status\":\"Pulling from library/x\",\"id\":\"1\"}\n".utf8))
                    c.onTermination = { _ in flag.set() }
                })
            }
        }
        let http = Hang()
        let task = Task { () -> Int in
            var n = 0
            for try await _ in DockerImages(http: http).pull("x") { n += 1 }
            return n
        }
        try await Task.sleep(for: .milliseconds(100))
        task.cancel()
        _ = try? await task.value
        try await Task.sleep(for: .milliseconds(100))
        #expect(http.closed.value)
    }

    @Test func images_engine_S08_badReference() async throws {
        let http = ScriptedHTTP()
        do {
            _ = try await collect(imagesEngine(http).pull("Not A Ref!!"))
            Issue.record("expected an error")
        } catch let error as DeskError {
            #expect(error.code == .invalidInput)
            #expect(error.message.contains("not a valid image name"))
        }
        #expect(http.requests.isEmpty)
    }

    @Test func images_engine_S09_remove() async throws {
        let http = ScriptedHTTP()
        http.on("DELETE /images/", golden: "delete-ok.json")
        try await imagesEngine(http).remove("alpine:3.20", force: false)
        #expect(http.requests == ["DELETE /images/alpine:3.20?force=0&noprune=0"])
    }

    @Test func images_engine_S09_removeUntagsByReference() async throws {
        // The Images page deletes a row by its reference: DELETE /images/{reference}, so dockerd (and fake-dockerd) untag only that
        // tag of an image with several; the slash of a repository is escaped and fake-dockerd decodes it.
        let http = ScriptedHTTP()
        http.on("DELETE /images/", golden: "delete-ok.json")
        try await imagesEngine(http).remove("grafana/grafana:11.3.0", force: false)
        #expect(http.requests == ["DELETE /images/grafana%2Fgrafana:11.3.0?force=0&noprune=0"])
    }

    @Test func images_engine_S10_removeInUse() async throws {
        let http = ScriptedHTTP()
        http.on("DELETE /images/", 409, body: #"{"message":"conflict: unable to delete (must be forced)"}"#)
        do {
            try await imagesEngine(http).remove("nginx:1.27", force: false)
            Issue.record("expected an error")
        } catch let error as DeskError {
            #expect(error.code == .inUse)
            #expect(error.recovery?.contains("force") == true)
        }
    }

    @Test func images_engine_S11_removeForce() async throws {
        let http = ScriptedHTTP()
        http.on("DELETE /images/", golden: "delete-ok.json")
        try await imagesEngine(http).remove("sha256:abc", force: true)
        #expect(http.requests == ["DELETE /images/sha256:abc?force=1&noprune=0"])
    }

    @Test func images_engine_S12_removeMissing() async throws {
        let http = ScriptedHTTP()
        http.on("DELETE /images/", 404, body: #"{"message":"No such image: nope:1"}"#)
        do {
            try await imagesEngine(http).remove("nope:1", force: false)
            Issue.record("expected an error")
        } catch let error as DeskError {
            #expect(error.code == .imageNotFound)
            #expect(error.message.contains("nope:1"))
        }
    }

    @Test func images_engine_S13_pruneDangling() async throws {
        let http = ScriptedHTTP()
        http.on("POST /images/prune", golden: "prune.json")
        let result = try await imagesEngine(http).prune(all: false)
        #expect(http.requests == ["POST /images/prune?filters=%7B%22dangling%22%3A%5B%22true%22%5D%7D"])
        #expect(result.deleted == ["old:1", "sha256:cccc"])
    }

    @Test func images_engine_S14_pruneAll() async throws {
        let http = ScriptedHTTP()
        http.on("POST /images/prune", golden: "prune-none.json")
        let result = try await imagesEngine(http).prune(all: true)
        #expect(http.requests == ["POST /images/prune?filters=%7B%22dangling%22%3A%5B%22false%22%5D%7D"])
        #expect(result == PruneResult(deleted: [], reclaimedBytes: 0))
    }

    @Test func images_engine_S15_pruneSpace() async throws {
        let http = ScriptedHTTP()
        http.on("POST /images/prune", golden: "prune.json")
        #expect(try await imagesEngine(http).prune(all: false).reclaimedBytes == 92_274_688)
    }

    @Test func images_engine_S16_searchRanked() async throws {
        // Docker Hub's web API shape.
        let body = #"{"results":[{"repo_name":"bitnami/redis","short_description":"B","star_count":300,"is_official":false},{"repo_name":"valkey","short_description":"V","star_count":50,"is_official":true},{"repo_name":"redis","short_description":"R","star_count":13000,"is_official":true}]}"#
        let fetcher = ScriptedFetcher(body: Data(body.utf8))
        let results = try await DockerHubCatalog(fetcher: fetcher).search("redis")
        #expect(results.map(\.name) == ["redis", "valkey", "bitnami/redis"])
        #expect(fetcher.seen.urls.first?.absoluteString.contains("query=redis") == true)
    }

    @Test func images_engine_S17_tags() async throws {
        let fetcher = ScriptedFetcher(body: ImagesGolden.data("hub-tags.json"))
        let catalog = DockerHubCatalog(fetcher: fetcher)
        let redis = try #require(ImageReference("redis"))
        let tags = try #require(try await catalog.tags(of: redis))
        #expect(tags.map(\.name) == ["7", "latest", "old"])
        #expect(tags[0].platforms.map(\.architecture) == ["arm64", "amd64"])
        #expect(tags[0].lastUpdated != nil && tags[2].lastUpdated == nil)
        #expect(fetcher.seen.urls.first?.path == "/v2/namespaces/library/repositories/redis/tags")
        let ghcr = try #require(ImageReference("ghcr.io/owner/app"))
        let other = try await catalog.tags(of: ghcr)
        #expect(other == nil)
    }

    @Test func images_engine_S18_hubLimits() async throws {
        let redis = try #require(ImageReference("redis"))
        for (fetcher, text) in [(ScriptedFetcher(status: 429), "limiting"), (ScriptedFetcher(fail: true), "not reachable")] {
            do {
                _ = try await DockerHubCatalog(fetcher: fetcher).tags(of: redis)
                Issue.record("expected an error")
            } catch let error as DeskError {
                #expect(error.message.contains(text))
            }
        }
    }
}

final class LockedFlag: @unchecked Sendable {
    private let lock = NSLock()
    private var flag = false
    func set() { lock.withLock { flag = true } }
    var value: Bool { lock.withLock { flag } }

    // b-rev-3-04, 14: a refused pull keeps the registry text; a private image says sign-in is not supported.
    @Test func images_engine_S20_pullRefusedBeforeStream() async throws {
        let http = ScriptedHTTP()
        http.on("POST /images/create", 404, body: #"{"message":"pull access denied for owner/x, repository does not exist or may require 'docker login'"}"#)
        let error = await #expect(throws: DeskError.self) { _ = try await collect(imagesEngine(http).pull("owner/x:1")) }
        #expect(error?.message.contains("pull access denied") == true)
        #expect(error?.recovery?.contains("List the images") == false)
        #expect(error?.recovery?.contains("not support") == true)
    }

    // b-rev-3-03: a delete by id of an image with several tags is not "in use by a container".
    @Test func images_engine_S21_removeMultiTag() async throws {
        let http = ScriptedHTTP()
        http.on("DELETE /images/", 409, body: #"{"message":"conflict: unable to delete 3f2a1b (must be forced) - image is referenced in multiple repositories"}"#)
        let error = await #expect(throws: DeskError.self) { try await imagesEngine(http).remove("3f2a1b", force: false) }
        #expect(error?.code == .inUse)
        #expect(error?.message.contains("is in use by a container") == false)
        #expect(error?.recovery?.contains("by tag") == true)
    }

    // b-rev-3-15: only linux platforms are listed.
    @Test func images_engine_S22_tagsLinuxOnly() async throws {
        let catalog = DockerHubCatalog(fetcher: ScriptedFetcher(body: ImagesGolden.data("hub-tags.json")))
        let redis = try #require(ImageReference("redis"))
        let tags = try #require(try await catalog.tags(of: redis))
        #expect(tags[0].platforms.allSatisfy { $0.os == "linux" } && tags[0].platforms.count == 2)
    }
}
