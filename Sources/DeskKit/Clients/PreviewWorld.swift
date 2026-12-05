import ConcurrencyExtras
import Foundation

/// Where every client's `previewValue` comes from. DeskKit cannot see DeskFakes (the arrow goes the other way), so DeskFakes installs
/// the fake world's clients here (`World.installAsPreview()`); until then a preview value is the unimplemented client.
public enum PreviewWorld {
    private static let values = LockIsolated<[ObjectIdentifier: any Sendable]>([:])

    /// Installs the preview value of one client type.
    public static func install<Client: Sendable>(_ value: Client) {
        values.withValue { $0[ObjectIdentifier(Client.self)] = value }
    }

    /// The installed preview value of a client type, if any.
    public static func value<Client: Sendable>(_ type: Client.Type) -> Client? {
        values.value[ObjectIdentifier(type)] as? Client
    }
}
