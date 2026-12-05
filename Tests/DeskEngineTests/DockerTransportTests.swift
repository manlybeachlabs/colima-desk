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
