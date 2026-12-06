import Dependencies
import DependenciesMacros
import Foundation

// CONTRACT-REQUEST: a host call that saves bytes in the Downloads folder (HostClient has only openURL, revealInFinder, copy).
// Local to the Files tab until the coordinator moves it into DeskKit.

/// Saves a downloaded file in the Mac's Downloads folder; a name that is taken gets " 2", " 3" ... before the extension.
@DependencyClient
public struct FilesSaveClient: Sendable {
    public var saveToDownloads: @Sendable (_ name: String, _ data: Data) async throws -> URL
}

extension FilesSaveClient: DependencyKey {
    public static let liveValue = FilesSaveClient(saveToDownloads: { name, data in
        let manager = FileManager.default
        let folder = try manager.url(for: .downloadsDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
        let safe = (name as NSString).lastPathComponent
        let stem = (safe as NSString).deletingPathExtension
        let ext = (safe as NSString).pathExtension
        var url = folder.appendingPathComponent(safe)
        var number = 2
        while manager.fileExists(atPath: url.path) {
            url = folder.appendingPathComponent(ext.isEmpty ? "\(stem) \(number)" : "\(stem) \(number).\(ext)")
            number += 1
        }
        try data.write(to: url, options: .withoutOverwriting)
        return url
    })
    public static let testValue = FilesSaveClient()
    public static let previewValue = FilesSaveClient(saveToDownloads: { name, _ in URL(fileURLWithPath: "/tmp/Downloads/\(name)") })
}

extension DependencyValues {
    public var filesSaveClient: FilesSaveClient {
        get { self[FilesSaveClient.self] }
        set { self[FilesSaveClient.self] = newValue }
    }
}
