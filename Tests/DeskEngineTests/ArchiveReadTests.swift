import DeskKit
import Foundation
import Testing
@testable import DeskEngine

struct ArchiveReadTests {
    func route(_ path: String, _ items: [TarBuilder.Item], piece: Int = 4096) -> CannedRequester {
        CannedRequester(routes: ["/containers/c1/archive?path=\(path)": .success(TarBuilder.archive(items))], pieceSize: piece)
    }

    @Test func S12_readFile() async throws {
        let r = route("/etc/hostname", [TarBuilder.file("hostname", "c1\n")])
        let data = try await DockerArchive.read("c1", path: "/etc/hostname", maxBytes: 1000, over: r)
        #expect(String(decoding: data, as: UTF8.self) == "c1\n")
    }

    @Test func S13_limit() async throws {
        let big = String(repeating: "0123456789", count: 200_000)   // 2 MB
        let r = route("/big", [TarBuilder.file("big", big)], piece: 8192)
        let data = try await DockerArchive.read("c1", path: "/big", maxBytes: 1000, over: r)
        #expect(data.count == 1000)
        #expect(String(decoding: data, as: UTF8.self) == String(big.prefix(1000)))
        #expect(r.served.bytes < 1_000_000, "stopped reading early, served \(r.served.bytes)")
    }

    @Test func S13_streamKeepsEverything() async throws {
        let big = String(repeating: "abcdefgh", count: 50_000)
        let r = route("/big", [TarBuilder.file("big", big)], piece: 1000)
        var total = 0
        for try await piece in DockerArchive.stream("c1", path: "/big", over: r) { total += piece.count }
        #expect(total == big.utf8.count)
    }

    @Test func S14_folderRefused() async {
        let r = route("/etc", [TarBuilder.dir("etc/")])
        await #expect(throws: DeskError.self) { _ = try await DockerArchive.read("c1", path: "/etc", maxBytes: 10, over: r) }
        do { _ = try await DockerArchive.read("c1", path: "/etc", maxBytes: 10, over: r) } catch let error as DeskError {
            #expect(error.message.contains("folder"))
        } catch {}
    }

    @Test func S15_notFound() async {
        let r = CannedRequester(routes: [:])
        do { _ = try await DockerArchive.read("c1", path: "/nope", maxBytes: 10, over: r); Issue.record("no error") } catch let error as DeskError {
            #expect(error.message == "/nope was not found in the container")
        } catch { Issue.record("wrong error") }
        do { _ = try await DockerArchive.list("c1", path: "/nope", over: r); Issue.record("no error") } catch let error as DeskError {
            #expect(error.message.contains("not found"))
        } catch { Issue.record("wrong error") }
    }

    @Test func S16_linkIsFollowed() async throws {
        let r = CannedRequester(routes: [
            "/containers/c1/archive?path=/etc/link": .success(TarBuilder.archive([TarBuilder.Item(name: "link", type: "2", link: "hostname")])),
            "/containers/c1/archive?path=/etc/hostname": .success(TarBuilder.archive([TarBuilder.file("hostname", "c1\n")])),
        ])
        let data = try await DockerArchive.read("c1", path: "/etc/link", maxBytes: 100, over: r)
        #expect(String(decoding: data, as: UTF8.self) == "c1\n")
    }
}
