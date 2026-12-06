import CastleDesign
import Foundation

public enum FilesText {
    public static func size(_ bytes: Int64) -> String { PlainSize.text(bytes) }
    public static let emptyFolder = "This folder is empty"
    public static let listingTruncated = "This folder holds too much to list in full: some entries are not shown."
    public static let noPreviewBinary = "No preview for this kind of file"
    public static func saved(_ name: String) -> String { "Saved \(name) to Downloads" }
    public static let copied = "Copied"

    /// "3 hr. ago" style, fixed locale so pictures do not move.
    public static func modified(_ date: Date?, now: Date = Date()) -> String {
        guard let date else { return "–" }
        let formatter = RelativeDateTimeFormatter()
        formatter.locale = PlainSize.outputLocale
        formatter.unitsStyle = .short
        return formatter.localizedString(for: date, relativeTo: now)
    }
}
