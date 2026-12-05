import DeskKit
import Foundation

/// Files inside a container through `GET /containers/{id}/archive?path=…` (the engine answers with a tar stream).
///
/// A folder comes back as a tar of the folder and everything below it, depth first. The listing keeps only the direct children and
/// never holds content: the tar is read as it arrives and the connection is closed once enough has been seen
/// (`maxScannedEntries`), so a huge tree costs time, not memory. A file comes back as a tar of one entry; its bytes are kept up to the limit
/// and the connection is closed after that.
public enum DockerArchive {
    /// Upper bound on entries looked at for one listing.
    public static let maxScannedEntries = 100_000
    static let maxLinkHops = 8

    // MARK: List

    public static func list(_ id: String, path rawPath: String, over transport: any DockerRequesting) async throws -> [FileEntry] {
        try await listing(id, path: rawPath, over: transport).entries
    }

    /// The direct children of a folder. `truncated` is true when the scan stopped at `maxScanned` entries or `timeLimit`
    /// before the end of the tar (the tar is depth first, so later direct children may be missing).
    /// A path that is a symbolic link is followed (the engine archives the link itself unless the path ends in `/.`).
    public static func listing(_ id: String, path rawPath: String, over transport: any DockerRequesting,
                               maxScanned: Int = maxScannedEntries, timeLimit: Duration = .seconds(20)) async throws -> FileListing {
        let path = normalize(rawPath)
        var requestPath = path
        var followed = false
        while true {
            let result = try await scan(id, path: path, request: requestPath, over: transport, maxScanned: maxScanned, timeLimit: timeLimit)
            if result.rootKind == .symlink, !followed {
                // The engine gave the link, not its folder: ask again for what it points to.
                followed = true
                requestPath = path == "/" ? "/." : path + "/."
                continue
            }
            return result.listing
        }
    }

    private struct Scan {
        var rootKind: TarEntry.Kind?
        var listing: FileListing
    }

    private static func scan(_ id: String, path: String, request: String, over transport: any DockerRequesting,
                             maxScanned: Int, timeLimit: Duration) async throws -> Scan {
        let body = try await get(id, request, transport)
        let started = ContinuousClock.now
        var reader = TarReader()
        var root: String?
        var rootEntry: TarEntry?
        var result: [FileEntry] = []
        var scanned = 0
        var truncated = false
        outer: for try await piece in body {
            for event in reader.feed(piece) {
                switch event {
                case .entry(let entry):
                    scanned += 1
                    if root == nil {
                        root = trim(entry.name)
                        rootEntry = entry
                        continue
                    }
                    if rootEntry?.kind != .directory { continue }
                    guard let relative = relativeName(entry.name, root: root ?? ""), !relative.isEmpty, !relative.contains("/") else { continue }
                    result.append(fileEntry(entry, name: relative, parent: path))
                case .data, .endEntry:
                    break
                }
            }
            if reader.isFinished { break outer }
            if scanned >= maxScanned || ContinuousClock.now - started > timeLimit {
                truncated = true
                break outer
            }
        }
        guard let rootEntry else { throw DeskError(.invalidInput, "\(path) was not found in the container", recovery: "Check the path") }
        if rootEntry.kind == .symlink { return Scan(rootKind: .symlink, listing: FileListing(entries: [], truncated: false)) }
        if rootEntry.kind != .directory {
            // A single file: show it as its own entry, like `ls file`, with its own size, mode and time.
            let name = trim(root ?? "").split(separator: "/").last.map(String.init) ?? path
            return Scan(rootKind: rootEntry.kind, listing: FileListing(entries: [fileEntry(rootEntry, name: name, parent: (path as NSString).deletingLastPathComponent, path: path)], truncated: false))
        }
        return Scan(rootKind: .directory, listing: FileListing(entries: sort(result), truncated: truncated))
    }

    /// Folders first, then names in order.
    static func sort(_ entries: [FileEntry]) -> [FileEntry] {
        entries.sorted { lhs, rhs in
            let lhsFolder = lhs.kind == .directory, rhsFolder = rhs.kind == .directory
            if lhsFolder != rhsFolder { return lhsFolder }
            return lhs.name.localizedStandardCompare(rhs.name) == .orderedAscending
        }
    }

    // MARK: Read

    /// The first `maxBytes` of a file. Follows a link to its target.
    public static func read(_ id: String, path rawPath: String, maxBytes: Int, over transport: any DockerRequesting) async throws -> Data {
        var path = normalize(rawPath)
        for _ in 0..<maxLinkHops {
            switch try await readOnce(id, path: path, maxBytes: maxBytes, over: transport) {
            case .data(let data): return data
            case .link(let target):
                path = target.hasPrefix("/") ? normalize(target) : normalize((path as NSString).deletingLastPathComponent + "/" + target)
            }
        }
        throw DeskError(.invalidInput, "Too many links to follow for \(rawPath)")
    }

    /// Streams a file's bytes in pieces, for large files.
    public static func stream(_ id: String, path rawPath: String, over transport: any DockerRequesting) -> AsyncThrowingStream<Data, any Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let path = normalize(rawPath)
                    let body = try await get(id, path, transport)
                    var reader = TarReader()
                    var seenFirst = false
                    for try await piece in body {
                        for event in reader.feed(piece) {
                            switch event {
                            case .entry(let entry):
                                if !seenFirst, entry.kind == .directory { throw DeskError(.invalidInput, "\(path) is a folder, not a file") }
                                seenFirst = true
                            case .data(let data): continuation.yield(data)
                            case .endEntry: break
                            }
                        }
                        if reader.isFinished { break }
                    }
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: DeskError.wrap(error))
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    enum ReadResult { case data(Data), link(String) }

    static func readOnce(_ id: String, path: String, maxBytes: Int, over transport: any DockerRequesting) async throws -> ReadResult {
        let body = try await get(id, path, transport)
        var reader = TarReader()
        var data = Data()
        var first: TarEntry?
        outer: for try await piece in body {
            for event in reader.feed(piece) {
                switch event {
                case .entry(let entry):
                    if first == nil {
                        first = entry
                        switch entry.kind {
                        case .directory: throw DeskError(.invalidInput, "\(path) is a folder, not a file", recovery: "List it instead")
                        case .symlink: return .link(entry.linkName)
                        case .file: break
                        default: throw DeskError(.invalidInput, "\(path) is not a regular file")
                        }
                    } else {
                        break outer
                    }
                case .data(let chunk):
                    if data.count < maxBytes { data.append(chunk.prefix(maxBytes - data.count)) }
                    if data.count >= maxBytes { break outer }
                case .endEntry:
                    break
                }
            }
            if reader.isFinished { break }
        }
        guard first != nil else { throw DeskError(.invalidInput, "\(path) was not found in the container", recovery: "Check the path") }
        return .data(data)
    }

    static func get(_ id: String, _ path: String, _ transport: any DockerRequesting) async throws -> AsyncThrowingStream<Data, any Error> {
        try await DockerErrors.map(.path(path, in: id)) { try await transport.get("/containers/\(id)/archive", query: ["path": path]) }
    }

    // MARK: Names

    static func normalize(_ path: String) -> String {
        var parts: [Substring] = []
        for part in path.split(separator: "/") {
            if part == "." { continue }
            if part == ".." { _ = parts.popLast(); continue }
            parts.append(part)
        }
        return "/" + parts.joined(separator: "/")
    }

    static func trim(_ name: String) -> String {
        var name = name
        while name.hasPrefix("./") { name.removeFirst(2) }
        while name.hasSuffix("/") && name.count > 1 { name.removeLast() }
        return name
    }

    /// The part of `name` below `root`; nil when it is not below it. A root of `/`, `.` or empty means the whole name.
    static func relativeName(_ name: String, root: String) -> String? {
        let name = trim(name)
        if ["", ".", "/"].contains(root) {
            return name.hasPrefix("/") ? String(name.dropFirst()) : name
        }
        guard name.hasPrefix(root + "/") else { return nil }
        return String(name.dropFirst(root.count + 1))
    }

    static func fileEntry(_ entry: TarEntry, name: String, parent: String, path fixedPath: String? = nil) -> FileEntry {
        let kind: FileEntry.Kind
        switch entry.kind {
        case .directory: kind = .directory
        case .file, .hardlink: kind = .file
        case .symlink: kind = .symlink
        case .other: kind = .other
        }
        return FileEntry(
            path: fixedPath ?? (parent == "/" ? "/" + name : parent + "/" + name), name: name, kind: kind, size: entry.kind == .directory ? 0 : entry.size,
            modified: entry.modified, mode: modeString(entry.mode, kind: kind), linkTarget: entry.kind == .symlink ? entry.linkName : nil
        )
    }

    /// `-rw-r--r--` style.
    static func modeString(_ mode: Int, kind: FileEntry.Kind) -> String {
        let lead: Character = switch kind { case .directory: "d"; case .symlink: "l"; case .file: "-"; case .other: "?" }
        let bits = Array("rwxrwxrwx")
        var text = String(lead)
        for index in 0..<9 { text.append(mode & (1 << (8 - index)) != 0 ? bits[index] : "-") }
        return text
    }
}

/// The archive part of the Docker port, on the engine transport.
public struct DockerArchiveAdapter: Sendable {
    let transport: any DockerRequesting

    public init(engine: DockerEngine) { transport = EngineRequester(engine: engine) }
    public init(transport: any DockerRequesting) { self.transport = transport }

    public func listDirectory(_ id: String, path: String) async throws -> [FileEntry] { try await DockerArchive.list(id, path: path, over: transport) }
    public func listing(_ id: String, path: String) async throws -> FileListing { try await DockerArchive.listing(id, path: path, over: transport) }
    public func readFile(_ id: String, path: String, maxBytes: Int) async throws -> Data { try await DockerArchive.read(id, path: path, maxBytes: maxBytes, over: transport) }
    public func streamFile(_ id: String, path: String) -> AsyncThrowingStream<Data, any Error> { DockerArchive.stream(id, path: path, over: transport) }
}
