import Foundation

/// The progress of sending a file to Docker: an image to load (Import on the Images page) or an archive into a new volume (Import from File…
/// on the New Volume sheet). `made` is set by the last event, once Docker took the file: what it made (the loaded image references, the volume).
public struct UploadProgress: Equatable, Hashable, Codable, Sendable {
    public var sentBytes: Int64
    public var totalBytes: Int64
    public var made: [String]?

    public init(sentBytes: Int64, totalBytes: Int64, made: [String]? = nil) {
        self.sentBytes = sentBytes
        self.totalBytes = totalBytes
        self.made = made
    }

    /// 0 to 1.
    public var fraction: Double { totalBytes > 0 ? min(1, Double(sentBytes) / Double(totalBytes)) : 0 }
    public var isDone: Bool { made != nil }
}
