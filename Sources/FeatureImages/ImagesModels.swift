import DeskKit
import Foundation

/// One row of the list: an image shown under one of its tags (a dangling image has no tag).
public struct ImageRow: Identifiable, Equatable, Sendable {
    public var image: ContainerImage
    public var reference: String?

    public var id: String { image.id + "|" + (reference ?? "") }
    public var repository: String { reference.map { ImageReferenceText.split($0).repository } ?? "<none>" }
    public var tag: String { reference.map { ImageReferenceText.split($0).tag ?? "latest" } ?? "<none>" }
    /// The name a dialog uses: `redis:7`, or the short id of a dangling image.
    public var displayName: String { reference ?? image.shortID }
    /// The suffix of accessibility ids: `<short id>-<tag>`.
    public var idSuffix: String { image.shortID + "-" + tag.replacingOccurrences(of: "<", with: "").replacingOccurrences(of: ">", with: "") }

    public static func rows(for images: [ContainerImage]) -> [ImageRow] {
        images.flatMap { image in
            image.tags.isEmpty ? [ImageRow(image: image, reference: nil)] : image.tags.map { ImageRow(image: image, reference: $0) }
        }
    }
}

public enum SortField: String, CaseIterable, Equatable, Sendable {
    case repository, size, created, inUse

    public var title: String {
        switch self {
        case .repository: "Repository"
        case .size: "Size"
        case .created: "Created"
        case .inUse: "In use"
        }
    }

    /// The direction a column starts in the first time it is pressed: names A to Z, numbers and dates biggest or newest first.
    public var startsAscending: Bool { self == .repository }
}

public enum ImageReferenceText {
    /// `prom/prometheus:v3.0.0` into repository and tag; a colon before a slash is a registry port, not a tag.
    public static func split(_ reference: String) -> (repository: String, tag: String?) {
        let lastSlash = reference.lastIndex(of: "/")
        if let colon = reference.lastIndex(of: ":"), lastSlash.map({ colon > $0 }) ?? true {
            return (String(reference[..<colon]), String(reference[reference.index(after: colon)...]))
        }
        return (reference, nil)
    }

    public enum Check: Equatable, Sendable {
        case empty
        case problem(String)
        case ok
    }

    /// The reference rules of Docker, as one sentence when they are broken (lowercase path parts, a tag of word characters).
    public static func check(_ text: String) -> Check {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        if trimmed.isEmpty { return .empty }
        if trimmed.contains(where: \.isWhitespace) { return .problem("An image name has no spaces") }
        let parts = split(trimmed)
        if parts.repository.isEmpty { return .problem("Add the image name before the tag") }
        if parts.tag?.isEmpty == true { return .problem("Add a tag after the colon, or remove the colon") }
        let allowed = Set("abcdefghijklmnopqrstuvwxyz0123456789._-/:")
        if parts.repository.contains(where: { !allowed.contains($0) }) { return .problem("Image names use lowercase letters, digits and . _ - /") }
        if parts.repository.hasPrefix("/") || parts.repository.hasSuffix("/") || parts.repository.contains("//") { return .problem("Check the slashes in the image name") }
        if let tag = parts.tag, tag.count > 128 || tag.contains(where: { !($0.isLetter || $0.isNumber || "._-".contains($0)) }) {
            return .problem("A tag uses letters, digits and . _ -")
        }
        return .ok
    }
}

public enum ImagesFormat {
    /// "3 days ago" against a fixed `now`, so a picture and a test read the same.
    public static func created(_ date: Date, now: Date) -> String {
        let seconds = max(0, now.timeIntervalSince(date))
        let minutes = Int(seconds / 60), hours = minutes / 60, days = hours / 24
        switch days {
        case 0: return hours == 0 ? (minutes <= 1 ? "Just now" : "\(minutes) minutes ago") : (hours == 1 ? "1 hour ago" : "\(hours) hours ago")
        case 1: return "Yesterday"
        case 2..<14: return "\(days) days ago"
        case 14..<60: return "\(days / 7) weeks ago"
        case 60..<730: return "\(days / 30) months ago"
        default: return "\(days / 365) years ago"
        }
    }

    public static func inUse(_ containers: Int) -> String {
        switch containers {
        case 0: "Unused"
        case 1: "1 container"
        default: "\(containers) containers"
        }
    }

    public static func count(_ n: Int, _ noun: String) -> String { n == 1 ? "1 \(noun)" : "\(n) \(noun)s" }
}

/// Byte and number formatting for the page (decimal units, like Docker).
public enum PlainSize {
    public static let outputLocale = Locale(identifier: "en_US")

    public static func disk(_ bytes: Int64) -> String {
        let f = ByteCountFormatter()
        f.countStyle = .file
        f.allowedUnits = [.useKB, .useMB, .useGB, .useTB]
        return f.string(fromByteCount: bytes)
    }

    public static func megabytes(_ bytes: Int64) -> String {
        let mb = Double(bytes) / 1_000_000
        return mb >= 10 ? "\(Int(mb.rounded())) MB" : "\(number(mb, fractionDigits: 1)) MB"
    }

    public static func number(_ value: Double, fractionDigits: Int) -> String {
        value.formatted(.number.precision(.fractionLength(fractionDigits)).locale(outputLocale))
    }
}
