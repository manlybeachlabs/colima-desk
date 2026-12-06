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
        case 60..<365: return "\(days / 30) months ago"
        case 365..<730: return "1 year ago"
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

/// The architecture badge of an image row (parity I3: OrbStack marks an image that is not the machine's own, "amd64").
public enum ImageArch {
    /// The architecture of the Mac, which a Colima machine runs by default (Docker's names).
    public static var native: String {
        #if arch(arm64)
        "arm64"
        #else
        "amd64"
        #endif
    }

    /// Docker's name for an architecture ("aarch64" is "arm64", "x86_64" is "amd64").
    public static func dockerName(_ architecture: String) -> String {
        switch architecture.lowercased() {
        case "aarch64", "arm64/v8": "arm64"
        case "x86_64", "x86-64": "amd64"
        default: architecture.lowercased()
        }
    }

    /// The badge words, or nil when the image is the machine's own architecture or its architecture is unknown.
    public static func badge(_ architecture: String, native: String = ImageArch.native) -> String? {
        guard !architecture.isEmpty else { return nil }
        let name = dockerName(architecture)
        return name == dockerName(native) ? nil : name
    }
}
