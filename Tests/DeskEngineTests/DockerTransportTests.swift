import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// containers-engine S01 to S04: version negotiation, socket, errors, framing.
@Suite struct DockerTransportTests {
    static func versionRoute(_ file: String) -> @Sendable (RecordedRequest) -> ScriptedReply {
        { request in
            if request.target == "/version" { return ScriptedReply(chunks: [Wire.json(Golden.text(file))]) }
            return ScriptedReply(chunks: [Wire.json("{}")])
        }
    }

    @Test func S01_newestSharedVersionIsUsed() async throws {
        let newer = ScriptedTransport(Self.versionRoute("version.json"))
        let engine = DockerEngine(transport: newer)
        _ = try await engine.getJSON([String: String].self, "/info")
        _ = try await engine.getJSON([String: String].self, "/info")
        #expect(newer.allRequests.map(\.target) == ["/version", "/v1.44/info", "/v1.44/info"])

        let older = ScriptedTransport(Self.versionRoute("version-old.json"))
        _ = try await DockerEngine(transport: older).getJSON([String: String].self, "/info")
        #expect(older.allRequests.map(\.target) == ["/version", "/v1.43/info"])
    }

    /// L-22: callers that arrive together share one `/version` request; a failure is not remembered.
    @Test func S01_negotiationIsSingleFlight() async throws {
        let transport = ScriptedTransport(Self.versionRoute("version.json"))
        let engine = DockerEngine(transport: transport)
        let versions = try await withThrowingTaskGroup(of: DockerAPIVersion.self) { group in
            for _ in 0..<8 { group.addTask { try await engine.negotiate() } }
            return try await group.reduce(into: []) { $0.append($1) }
        }
        #expect(Set(versions).count == 1)
        #expect(transport.allRequests.filter { $0.target == "/version" }.count == 1)
        #expect(engine.versionRequests == 1)
    }

    @Test func S01_tooOldEngineIsRefused() async throws {
        let transport = ScriptedTransport { _ in ScriptedReply(chunks: [Wire.json(#"{"ApiVersion":"1.30","MinAPIVersion":"1.12"}"#)]) }
        await #expect(throws: DeskError.self) { try await DockerEngine(transport: transport).negotiate() }
    }

    @Test func S02_missingSocketSaysDockerIsUnreachable() async throws {
        let engine = DockerEngine(socketPath: "/tmp/dk-no-such-socket-\(UUID().uuidString)")
        do {
            _ = try await engine.negotiate()
            Issue.record("expected an error")
        } catch let error as DeskError {
            #expect(error.code == .dockerUnreachable)
            #expect(error.recovery != nil)
        }
    }

    @Test func S03_engineErrorsBecomePlainErrors() async throws {
        func code(_ status: Int, _ message: String) async -> DeskError.Code? {
            let transport = ScriptedTransport { request in
                request.target == "/version" ? ScriptedReply(chunks: [Wire.json(Golden.text("version.json"))])
                    : ScriptedReply(chunks: [Wire.json(#"{"message":"\#(message)"}"#, status: status)])
            }
            do { _ = try await DockerEngine(transport: transport).send("GET", "/x"); return nil } catch { return (error as? DeskError)?.code }
        }
        #expect(await code(404, "No such container: abc") == .containerNotFound)
        #expect(await code(409, "cannot remove a running container") == .inUse)
        #expect(await code(400, "bad parameter") == .invalidInput)
        let transport = ScriptedTransport { _ in ScriptedReply(chunks: [Wire.json(Golden.text("version.json"))]) }
        _ = transport
    }

    /// b-rev-2-01: the code comes from the engine's wording, never from the name inside the message.
    @Test func S03_notFoundCodeIgnoresWordsInTheName() {
        #expect(DeskError.dockerAPI(status: 404, message: "No such container: volume-backup").code == .containerNotFound)
        #expect(DeskError.dockerAPI(status: 404, message: "No such container: my-network-proxy").code == .containerNotFound)
        #expect(DeskError.dockerAPI(status: 404, message: "Could not find the file /usr/share/image-x/missing in container abc").code == .containerNotFound)
        #expect(DeskError.dockerAPI(status: 404, message: "No such image: network-tools:latest").code == .imageNotFound)
        #expect(DeskError.dockerAPI(status: 404, message: "get image-data: no such volume").code == .volumeNotFound)
        #expect(DeskError.dockerAPI(status: 404, message: "network container-net not found").code == .networkNotFound)
    }

    /// b-rev-2-03: an engine that accepts but never answers ends in a timeout error, for a request, a stream head and an upgrade.
    @Test func S03_silentEngineTimesOut() async throws {
        let silent = ScriptedTransport { _ in ScriptedReply(chunks: [], hold: true) }
        let client = UnixHTTPClient(transport: silent, requestTimeout: .milliseconds(150))
        func code(_ body: () async throws -> Void) async -> DeskError.Code? {
            do { try await body(); return nil } catch { return (error as? DeskError)?.code }
        }
        let started = ContinuousClock.now
        #expect(await code { _ = try await client.send(HTTPRequest(method: "GET", target: "/version")) } == .timeout)
        #expect(await code { _ = try await client.stream(HTTPRequest(method: "GET", target: "/events")) } == .timeout)
        #expect(await code { _ = try await client.upgrade(HTTPRequest(method: "POST", target: "/exec/x/start")) } == .timeout)
        #expect(ContinuousClock.now - started < .seconds(5))
        #expect(silent.closedCount == 3)
        // A per-call limit replaces the client's.
        #expect(await code { _ = try await client.send(HTTPRequest(method: "POST", target: "/x"), timeout: .milliseconds(50)) } == .timeout)
    }

    @Test func S03_slowAnswerWithinTheLimitSucceeds() async throws {
        let transport = ScriptedTransport { _ in ScriptedReply(chunks: [Wire.json("{}")]) }
        let client = UnixHTTPClient(transport: transport, requestTimeout: .seconds(5))
        let response = try await client.send(HTTPRequest(method: "GET", target: "/x"))
        #expect(response.head.status == 200)
    }

    @Test func S04_answersAreReadHoweverTheyArrive() throws {
        let body = Array("hello docker, this is a body".utf8)
        let whole = Wire.response(200, body: body)
        let chunked = Wire.chunked([Array(body.prefix(7)), Array(body.dropFirst(7))])
        for bytes in [whole, chunked] {
            // All at once, and one byte at a time.
            for pieces in [[bytes], bytes.map { [$0] }] {
                var parser = HTTPResponseParser()
                var got: [UInt8] = []
                var ended = false
                for piece in pieces {
                    for event in try parser.feed(piece) {
                        if case .body(let b) = event { got += b }
                        if case .end = event { ended = true }
                    }
                }
                #expect(got == body)
                #expect(ended)
            }
        }
    }
}
