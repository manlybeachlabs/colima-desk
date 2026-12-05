import ArgumentParser
import DeskKit
import Foundation

/// `cdesk files ls|cat <container> <path>`: files inside a container, read through the Docker archive API.
@available(macOS 26, *)
public struct FilesCommand: AsyncParsableCommand {
    public static let configuration = CommandConfiguration(
        commandName: "files",
        abstract: "Files inside a container: list a folder, read a file.",
        subcommands: [List.self, Cat.self]
    )

    @OptionGroup public var global: GlobalOptions

    public init() {}

    public struct List: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "ls", abstract: "List a folder inside a container.")

        @OptionGroup public var global: GlobalOptions
        @Argument(help: "Container name or id.") public var container: String
        @Argument(help: "Folder inside the container.") public var path = "/"
        @Option(name: [.short, .long], help: "The machine.") public var machine = "default"

        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                let listing = try await CLIRuntime.make().archive.listing(machine, container, path)
                Output.print(listing, global) { FilesFormat.table(listing.entries) + (listing.truncated ? "\n" + FilesFormat.truncatedListingNote : "") }
                if listing.truncated && !global.json { FileHandle.standardError.write(Data((FilesFormat.truncatedListingNote + "\n").utf8)) }
            }
        }
    }

    public struct Cat: AsyncParsableCommand {
        public static let configuration = CommandConfiguration(commandName: "cat", abstract: "Print a file inside a container.")

        @OptionGroup public var global: GlobalOptions
        @Argument(help: "Container name or id.") public var container: String
        @Argument(help: "File inside the container.") public var path: String
        @Option(name: .long, help: "Read at most this many bytes.") public var maxBytes = 1_048_576
        @Option(name: [.short, .long], help: "The machine.") public var machine = "default"

        public init() {}

        public func run() async throws {
            try await Output.run(global) {
                // One byte more than asked tells a file of exactly the limit from a longer one.
                let read = try await CLIRuntime.make().archive.read(machine, container, path, maxBytes + 1)
                let truncated = read.count > maxBytes
                let data = truncated ? read.prefix(maxBytes) : read
                if global.json {
                    Output.print(FilesFormat.content(path: path, data: Data(data), limit: maxBytes, truncated: truncated), global) { "" }
                } else {
                    FileHandle.standardOutput.write(Data(data))
                    if truncated { FileHandle.standardError.write(Data("(truncated at \(maxBytes) bytes; use --max-bytes for more)\n".utf8)) }
                }
            }
        }
    }
}

struct FileContent: Codable, Equatable {
    var path: String
    var bytes: Int
    /// The limit was reached, so the file may be longer.
    var truncated: Bool
    /// UTF-8 text, or nil for binary data.
    var text: String?
    var base64: String?
}

enum FilesFormat {
    static let truncatedListingNote = "(the list may be incomplete: the folder holds too much to scan)"

    static func content(path: String, data: Data, limit: Int, truncated: Bool? = nil) -> FileContent {
        let text = String(data: data, encoding: .utf8)
        return FileContent(path: path, bytes: data.count, truncated: truncated ?? (data.count >= limit), text: text, base64: text == nil ? data.base64EncodedString() : nil)
    }

    static func table(_ entries: [FileEntry]) -> String {
        let formatter = DateFormatter()
        formatter.dateFormat = "yyyy-MM-dd HH:mm"
        formatter.timeZone = TimeZone(identifier: "UTC")
        let rows = entries.map { entry -> [String] in
            let name = entry.kind == .directory ? entry.name + "/" : entry.linkTarget.map { entry.name + " -> " + $0 } ?? entry.name
            return [entry.mode, entry.kind == .directory ? "-" : String(entry.size), entry.modified.map { formatter.string(from: $0) } ?? "-", name]
        }
        return Output.table(["MODE", "SIZE", "MODIFIED (UTC)", "NAME"], rows)
    }
}
