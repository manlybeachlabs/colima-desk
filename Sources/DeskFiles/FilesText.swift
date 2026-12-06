import CastleDesign
import DeskKit
import Foundation

public enum FilesText {
    public static func size(_ bytes: Int64) -> String { PlainSize.text(bytes) }
    public static let emptyFolder = "This folder is empty"
    public static let listingTruncated = "This folder holds too much to list in full: some entries are not shown."
    public static let noPreviewBinary = "No preview for this kind of file"
    public static func saved(_ name: String) -> String { "Saved \(name) to Downloads" }
    public static let copied = "Copied"

    /// OrbStack's Date Modified: always absolute, "Nov 16, 2026 at 12:22 AM" (never "in 0 sec." for a date at or after now), fixed locale
    /// so pictures do not move; "–" when unknown.
    public static func modified(_ date: Date?, now: Date = Date(), timeZone: TimeZone = .current) -> String {
        guard let date else { return "–" }
        let formatter = DateFormatter()
        formatter.locale = PlainSize.outputLocale
        formatter.timeZone = timeZone
        formatter.dateStyle = .medium
        formatter.timeStyle = .short
        return formatter.string(from: date)
    }

    /// The Kind column: Folder, File, Symlink, Other.
    public static func kind(_ kind: FileEntry.Kind) -> String {
        switch kind {
        case .directory: "Folder"
        case .file: "File"
        case .symlink: "Symlink"
        case .other: "Other"
        }
    }
}
