import Foundation
import Testing
@testable import DeskEngine

struct ArchiveTarReaderTests {
    func events(_ data: Data, piece: Int) -> [TarReader.Event] {
        var reader = TarReader()
        var out: [TarReader.Event] = []
        var offset = 0
        while offset < data.count {
            let end = min(offset + piece, data.count)
            out += reader.feed(data[offset..<end])
            offset = end
        }
        return out
    }

    @Test func S17_longNamesAndPieces() {
        let longName = "deep/" + String(repeating: "x", count: 130) + ".txt"
        let content = String(repeating: "ab", count: 300)   // 600 bytes: not a multiple of 512
        let tar = TarBuilder.archive([TarBuilder.dir("deep/"), TarBuilder.file(longName, content), TarBuilder.file("deep/short", "hi")])
        for piece in [1, 7, 511, 513, 100_000] {
            let all = events(tar, piece: piece)
            var names: [String] = []
            var bodies: [String] = []
            var current = Data()
            for event in all {
                switch event {
                case .entry(let e): names.append(e.name)
                case .data(let d): current.append(d)
                case .endEntry: bodies.append(String(decoding: current, as: UTF8.self)); current = Data()
                }
            }
            #expect(names == ["deep/", longName, "deep/short"], "piece \(piece)")
            #expect(bodies == ["", content, "hi"], "piece \(piece)")
        }
    }

    @Test func S17_paxPathAndEnd() {
        let record = " path=pax/long-name\n"
        let length = record.utf8.count + String(record.utf8.count + 3).count
        let pax = Data("\(length)\(record)".utf8)
        var tar = TarBuilder.header(name: "PaxHeader", type: "x", size: pax.count, mode: 0, link: "", mtime: 0) + TarBuilder.pad(pax)
        tar += TarBuilder.header(name: "short", type: "0", size: 2, mode: 0o644, link: "", mtime: 0) + TarBuilder.pad(Data("ok".utf8))
        tar += Data(repeating: 0, count: 1024)
        var reader = TarReader()
        let all = reader.feed(tar)
        guard case .entry(let entry) = all.first else { Issue.record("no entry"); return }
        #expect(entry.name == "pax/long-name")
        #expect(reader.isFinished)
    }
}
