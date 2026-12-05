import AppKit
import Dependencies
import DependenciesMacros
import Foundation

/// Writes the log to a file the person chooses. Local to the Logs tab (there is no file client in DeskKit).
@DependencyClient
public struct LogFileClient: Sendable {
    /// Asks where to save, writes `text` there and returns the file name; nil when the person cancels.
    public var save: @Sendable (_ suggestedName: String, _ text: String) async throws -> String?
}

extension LogFileClient: DependencyKey {
    public static let liveValue = LogFileClient { name, text in
        let url: URL? = await MainActor.run {
            let panel = NSSavePanel()
            panel.nameFieldStringValue = name
            panel.canCreateDirectories = true
            return panel.runModal() == .OK ? panel.url : nil
        }
        guard let url else { return nil }
        try text.write(to: url, atomically: true, encoding: .utf8)
        return url.lastPathComponent
    }
    public static let testValue = LogFileClient()
    public static let previewValue = LogFileClient { name, _ in name }
}

extension DependencyValues {
    public var logFileClient: LogFileClient {
        get { self[LogFileClient.self] }
        set { self[LogFileClient.self] = newValue }
    }
}
