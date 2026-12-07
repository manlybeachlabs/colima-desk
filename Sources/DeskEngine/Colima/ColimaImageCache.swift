import Foundation

/// Colima's image cache, read only: with no terminal Colima prints `downloading disk image ...` and nothing else until the image is in
/// place, so the app measures the download itself from the newest file growing in the cache folder. It never writes there.
public enum ColimaImageCache {
    /// `$HOME/Library/Caches/colima/caches` (Go's user cache folder on macOS), or `DESK_COLIMA_CACHE_DIR` (the fake's private cache).
    public static func folder(environment: [String: String] = ProcessInfo.processInfo.environment) -> URL? {
        if let dir = environment["DESK_COLIMA_CACHE_DIR"], !dir.isEmpty { return URL(fileURLWithPath: dir) }
        guard let home = environment["HOME"], !home.isEmpty else { return nil }
        return URL(fileURLWithPath: home).appendingPathComponent("Library/Caches/colima/caches")
    }

    /// The size of every regular file under `folder` (symbolic links followed: a private home links its cache), by path.
    public static func sizes(in folder: URL) -> [String: (size: Int64, modified: Date)] {
        let root = folder.resolvingSymlinksInPath()
        let keys: [URLResourceKey] = [.isRegularFileKey, .fileSizeKey, .contentModificationDateKey]
        guard let walker = FileManager.default.enumerator(at: root, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles]) else { return [:] }
        var out: [String: (Int64, Date)] = [:]
        for case let url as URL in walker {
            guard let values = try? url.resourceValues(forKeys: Set(keys)), values.isRegularFile == true else { continue }
            out[url.path] = (Int64(values.fileSize ?? 0), values.contentModificationDate ?? .distantPast)
        }
        return out
    }

    /// One look: the bytes of the newest file that grew since `baseline` (a file new since then counts from 0); nil when none grew.
    public static func growing(in folder: URL, since baseline: [String: (size: Int64, modified: Date)]) -> Int64? {
        let now = sizes(in: folder)
        let grown = now.filter { path, entry in entry.size > (baseline[path]?.size ?? 0) }
        return grown.max { $0.value.modified < $1.value.modified }?.value.size
    }

    /// One look: the bytes of every file that grew since `baseline` together (Kubernetes is two files, the k3s program then its images; a
    /// finished `.downloading` file is renamed, the new name counts); nil when none grew.
    public static func grownTotal(in folder: URL, since baseline: [String: (size: Int64, modified: Date)]) -> Int64? {
        let grown = sizes(in: folder).filter { path, entry in entry.size > (baseline[path]?.size ?? 0) }
        return grown.isEmpty ? nil : grown.values.reduce(0) { $0 + $1.size }
    }

    /// Looks every `interval` until cancelled and reports the bytes of the growing file each time they change. Once the file has stopped
    /// growing for `stallAfter` at 90 % of the expected size or more, `stalled` is called once: Colima unpacks and checks the image then and
    /// prints nothing (it looked stuck at "332 of about 330 MB" for 20 s on the real tools).
    /// - Parameter total: add up every file that grew (Kubernetes) instead of the newest one (the Linux image).
    public static func watch(_ folder: URL, interval: Duration = .milliseconds(500), stallAfter: Duration = .seconds(2), expectedBytes: Int64 = 332_354_401,
                             total: Bool = false, report: @Sendable (Int64) -> Void, stalled: @Sendable () -> Void = {}) async {
        let baseline = sizes(in: folder)
        var last: Int64?
        var changed = ContinuousClock.now
        var toldStalled = false
        while !Task.isCancelled {
            if let bytes = total ? grownTotal(in: folder, since: baseline) : growing(in: folder, since: baseline), bytes != last {
                last = bytes
                changed = .now
                report(bytes)
            } else if !toldStalled, let last, Double(last) >= Double(expectedBytes) * 0.9, ContinuousClock.now - changed >= stallAfter {
                toldStalled = true
                stalled()
            }
            try? await Task.sleep(for: interval)
        }
    }
}
