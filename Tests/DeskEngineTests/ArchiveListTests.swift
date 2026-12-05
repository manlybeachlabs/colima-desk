import DeskKit
import Foundation
import Testing
@testable import DeskEngine

struct ArchiveListTests {
    func requester(_ path: String, _ items: [TarBuilder.Item]) -> CannedRequester {
        CannedRequester(routes: ["/containers/c1/archive?path=\(path)": .success(TarBuilder.archive(items))])
    }

    @Test func S10_listFolder() async throws {
        let tar = requester("/etc", [
            TarBuilder.dir("etc/"), TarBuilder.file("etc/hostname", "c1\n"), TarBuilder.dir("etc/conf.d/"),
            TarBuilder.file("etc/conf.d/deep", "not a direct child"),
        ])
        let entries = try await DockerArchive.list("c1", path: "/etc/", over: tar)
        #expect(entries.map(\.name) == ["conf.d", "hostname"])
        let hostname = try #require(entries.last)
        #expect(hostname.path == "/etc/hostname")
        #expect(hostname.kind == .file)
        #expect(hostname.size == 3)
        #expect(hostname.mode == "-rw-r--r--")
        #expect(hostname.modified == Date(timeIntervalSince1970: 1_700_000_000))
        #expect(entries.first?.mode == "drwxr-xr-x")
    }

    @Test func S11_sorting() async throws {
        let tar = requester("/", [
            TarBuilder.dir("./"), TarBuilder.file("./zeta", "z"), TarBuilder.dir("./var/"), TarBuilder.file("./Alpha", "a"), TarBuilder.dir("./app/"),
            TarBuilder.file("./var/log", "deep"),
        ])
        let entries = try await DockerArchive.list("c1", path: "/", over: tar)
        #expect(entries.map(\.name) == ["app", "var", "Alpha", "zeta"])
        #expect(entries.first?.path == "/app")
    }

    @Test func S16_linkTarget() async throws {
        let tar = requester("/bin", [TarBuilder.dir("bin/"), TarBuilder.Item(name: "bin/sh", type: "2", mode: 0o777, link: "busybox")])
        let entries = try await DockerArchive.list("c1", path: "/bin", over: tar)
        #expect(entries.first?.kind == .symlink)
        #expect(entries.first?.linkTarget == "busybox")
        #expect(entries.first?.mode == "lrwxrwxrwx")
    }
}
