import AppKit
import Dependencies
import DependenciesMacros
import Foundation

/// Side effects on the Mac itself, for every page: open a link (a published port), reveal a path in Finder,
/// copy text. Reducers never call AppKit directly; they go through this client.
/// Not part of `DeskClients`: it is the same for the fake and the live backend.
/// `liveValue` uses NSWorkspace and NSPasteboard; `previewValue` does nothing; `testValue` fails on any call.
@DependencyClient
public struct HostClient: Sendable {
    /// Open a URL in the default app (a browser for http).
    public var openURL: @Sendable (_ url: URL) async -> Void
    /// Show a file or folder selected in a Finder window.
    public var revealInFinder: @Sendable (_ path: String) async -> Void
    /// Put plain text on the general pasteboard.
    public var copy: @Sendable (_ text: String) async -> Void
    /// The Mac's memory in bytes (the recommended default machine's memory depends on it). 16 GB unless set.
    public var memoryBytes: @Sendable () -> UInt64 = { 16 << 30 }
}

extension HostClient {
    /// A host client without a memory answer: the memory reads as 16 GB (tests and surfaces built before `memoryBytes`).
    public init(openURL: @escaping @Sendable (_ url: URL) async -> Void, revealInFinder: @escaping @Sendable (_ path: String) async -> Void,
                copy: @escaping @Sendable (_ text: String) async -> Void) {
        self.init(openURL: openURL, revealInFinder: revealInFinder, copy: copy, memoryBytes: { 16 << 30 })
    }
}

extension HostClient: DependencyKey {
    public static let liveValue = HostClient(
        openURL: { url in
            await MainActor.run { _ = NSWorkspace.shared.open(url) }
        },
        revealInFinder: { path in
            await MainActor.run {
                NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: (path as NSString).expandingTildeInPath)])
            }
        },
        copy: { text in
            await MainActor.run {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
            }
        },
        memoryBytes: { ProcessInfo.processInfo.physicalMemory }
    )
    public static let testValue = HostClient()
    public static let previewValue = HostClient(openURL: { _ in }, revealInFinder: { _ in }, copy: { _ in }, memoryBytes: { 16 << 30 })
}

extension DependencyValues {
    public var hostClient: HostClient {
        get { self[HostClient.self] }
        set { self[HostClient.self] = newValue }
    }
}
