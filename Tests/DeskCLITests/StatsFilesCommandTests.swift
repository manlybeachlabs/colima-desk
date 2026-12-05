import ArgumentParser
import DeskKit
import Foundation
import Testing
@testable import DeskCLI

@Suite struct StatsFilesCommandTests {
    @Test func S18_statsOutput() throws {
        let sample = ContainerStats(containerID: "abcdef1234567890", time: Date(timeIntervalSince1970: 0), cpuPercent: 12.34, memoryBytes: 52_000_000,
                                    memoryLimitBytes: 2_000_000_000, networkRxBytes: 1500, networkTxBytes: 900, blockReadBytes: 0, blockWriteBytes: 2048, pids: 4)
        let report = StatsReport(samples: [sample], total: ContainerStats.total(of: [sample]))
        let text = StatsFormat.table(report, names: ["abcdef1234567890": "web"])
        #expect(text.contains("web") && text.contains("12.3%") && text.contains("49.6 MB / 1.9 GB") && text.contains("1.5 KB / 900 B"))
        #expect(text.contains("all containers"))
        #expect(StatsFormat.table(report, names: [:]).contains("abcdef123456"))
        let json = Output.json(Output.Envelope(ok: true, data: report, error: nil))
        #expect(json.contains("\"cpuPercent\" : 12.34") && json.contains("\"total\""))
        let command = try CDesk.parseAsRoot(["stats", "web", "--machine", "work", "--json"])
        #expect((command as? StatsCommand)?.container == "web")
        #expect((command as? StatsCommand)?.target.machine == "work")
        #expect((command as? StatsCommand)?.global.json == true)
    }

    @Test func S19_filesOutput() throws {
        let entries = [
            FileEntry(path: "/etc", name: "etc", kind: .directory, mode: "drwxr-xr-x"),
            FileEntry(path: "/sh", name: "sh", kind: .symlink, mode: "lrwxrwxrwx", linkTarget: "busybox"),
            FileEntry(path: "/hostname", name: "hostname", kind: .file, size: 13, modified: Date(timeIntervalSince1970: 1_700_000_000), mode: "-rw-r--r--"),
        ]
        let text = FilesFormat.table(entries)
        #expect(text.contains("etc/") && text.contains("sh -> busybox") && text.contains("2023-11-14 22:13"))
        let content = FilesFormat.content(path: "/x", data: Data("hi\n".utf8), limit: 100)
        #expect(content.text == "hi\n" && content.truncated == false && content.base64 == nil)
        let binary = FilesFormat.content(path: "/x", data: Data([0xff, 0xfe]), limit: 2)
        #expect(binary.text == nil && binary.base64 == "//4=" && binary.truncated)
        #expect(try CDesk.parseAsRoot(["files", "ls", "web", "/etc"]) is FilesCommand.List)
        let cat = try CDesk.parseAsRoot(["files", "cat", "web", "/etc/hosts", "--max-bytes", "10", "--json"]) as? FilesCommand.Cat
        #expect(cat?.maxBytes == 10 && cat?.global.json == true)
    }
}

@Suite struct MemoryTextTests {
    // m3-rev-5-07: the GUI and cdesk say the same figure, MB below a gigabyte.
    @Test func CASE_MONITOR_25_memoryFigureIsTheSameInGuiAndCli() {
        #expect(MemoryText.figure(39 << 20) == "39 MB")
        #expect(MemoryText.figure(104_332_000) == "99.5 MB")
        #expect(MemoryText.figure(Int64(2.4 * Double(1 << 30))) == "2.4 GB")
        #expect(MemoryText.figure(8 << 30) == "8 GB")
        #expect(MemoryText.figure(0) == "0 MB")
    }
}
