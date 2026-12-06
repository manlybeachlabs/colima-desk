import AppKit
import Dependencies
import DependenciesMacros
import Foundation
import UniformTypeIdentifiers

// The same file sits in FeatureImages and FeatureVolumes (a Feature cannot import another; DeskKit has no AppKit), so keep the copies equal.

/// Asks the person for a file to import (Import on the Images page, Import from File… on the New Volume sheet).
@DependencyClient
public struct ImportFileClient: Sendable {
    /// An open panel titled `title` for files with these extensions; nil when the person cancels. `DESK_OPEN_FILE=<path>` (UI flows over
    /// the fakes, which cannot drive an open panel) answers with that file without a panel.
    public var choose: @Sendable (_ title: String, _ extensions: [String]) async -> URL?
}

extension ImportFileClient: DependencyKey {
    public static let liveValue = ImportFileClient { title, extensions in
        if let path = ProcessInfo.processInfo.environment["DESK_OPEN_FILE"], !path.isEmpty { return URL(fileURLWithPath: path) }
        return await MainActor.run {
            let panel = NSOpenPanel()
            panel.title = title
            panel.prompt = "Import"
            panel.canChooseFiles = true
            panel.canChooseDirectories = false
            panel.allowsMultipleSelection = false
            panel.allowedContentTypes = extensions.compactMap { UTType(filenameExtension: $0) }
            return panel.runModal() == .OK ? panel.url : nil
        }
    }
    public static let testValue = ImportFileClient()
    public static let previewValue = ImportFileClient { _, _ in nil }
}

extension DependencyValues {
    public var importFileClient: ImportFileClient {
        get { self[ImportFileClient.self] }
        set { self[ImportFileClient.self] = newValue }
    }
}
