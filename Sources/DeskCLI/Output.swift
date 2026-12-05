import ArgumentParser
import DeskBackend
import DeskKit
import Foundation

/// Options every command takes (`cdesk --json machines list` or `cdesk machines list --json`).
public struct GlobalOptions: ParsableArguments {
    @Flag(name: .long, help: "Print JSON instead of text.")
    public var json = false

    public init() {}
}

/// Output and error formatting of every `cdesk` command, in one place.
///
/// Text goes to stdout; errors go to stderr as `cdesk: <message>` and a `hint:` line. With `--json` a result is printed as
/// `{"ok":true,"data":...}` and an error as `{"ok":false,"error":{"code":...,"message":...,"recovery":...}}` on stdout.
/// Exit status: 0 ok, 1 a DeskError, 64 a usage error (ArgumentParser; printed as plain text, also with `--json`), 69 not built yet.
public enum Output {
    static let encoder: JSONEncoder = {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        encoder.dateEncodingStrategy = .iso8601
        return encoder
    }()

    struct Envelope<T: Encodable>: Encodable {
        var ok: Bool
        var data: T?
        var error: DeskError?
    }

    /// Prints a result: JSON with `--json`, else the text.
    public static func print<T: Encodable>(_ value: T, _ global: GlobalOptions, text: () -> String) {
        if global.json {
            Swift.print(json(Envelope(ok: true, data: value, error: nil)))
        } else {
            Swift.print(text())
        }
    }

    /// Prints an error and returns the exit code to throw.
    public static func fail(_ error: any Error, _ global: GlobalOptions) -> ExitCode {
        let desk = DeskError.wrap(error)
        if global.json {
            Swift.print(json(Envelope<String>(ok: false, data: nil, error: desk)))
        } else {
            var lines = "cdesk: \(desk.message)\n"
            if let recovery = desk.recovery { lines += "hint: \(recovery)\n" }
            FileHandle.standardError.write(Data(lines.utf8))
        }
        return desk.code == .notBuiltYet ? ExitCode(69) : .failure
    }

    /// Runs a command body with the one error formatting.
    public static func run(_ global: GlobalOptions, _ body: () async throws -> Void) async throws {
        do {
            try await body()
        } catch let exit as ExitCode {
            throw exit
        } catch {
            throw fail(error, global)
        }
    }

    /// A plain text table with left-aligned columns.
    public static func table(_ headers: [String], _ rows: [[String]]) -> String {
        let all = [headers] + rows
        let widths = headers.indices.map { column in all.map { column < $0.count ? $0[column].count : 0 }.max() ?? 0 }
        return all.map { row in
            row.enumerated().map { column, cell in
                column == row.count - 1 ? cell : cell.padding(toLength: widths[column], withPad: " ", startingAt: 0)
            }.joined(separator: "  ")
        }.joined(separator: "\n")
    }

    /// One JSON value on one line (streams).
    public static func compactJSON<T: Encodable>(_ value: T) -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        encoder.dateEncodingStrategy = .iso8601
        return (try? encoder.encode(value)).map { String(decoding: $0, as: UTF8.self) } ?? "{}"
    }

    static func json<T: Encodable>(_ value: T) -> String {
        (try? encoder.encode(value)).map { String(decoding: $0, as: UTF8.self) } ?? "{}"
    }
}

/// Where a command gets its clients. The live backend (BKD-T1 fills the ports); tests replace `make`.
public enum CLIRuntime {
    nonisolated(unsafe) public static var make: @Sendable () -> DeskClients = { Backend.live().clients }
}
