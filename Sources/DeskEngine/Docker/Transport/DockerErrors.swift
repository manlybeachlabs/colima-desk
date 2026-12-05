import DeskKit
import Foundation

/// Errors of the Docker transport, all as `DeskError` (the one error model).
extension DeskError {
    static func socketUnavailable(path: String, reason: String) -> DeskError {
        DeskError(.dockerUnreachable, "Cannot reach Docker at \(path): \(reason)", recovery: "Start the machine, then try again")
    }

    static var connectionClosed: DeskError {
        DeskError(.dockerUnreachable, "The Docker connection closed unexpectedly", recovery: "Try again")
    }

    static func invalidResponse(_ detail: String) -> DeskError {
        DeskError(.commandFailed, "Docker sent an answer Colima Desk does not understand: \(detail)")
    }

    static func unsupportedEngine(_ detail: String) -> DeskError {
        DeskError(.commandFailed, "This Docker engine is not supported: \(detail)", recovery: "Update Colima and Docker")
    }

    /// The engine took longer than the limit to answer.
    static func engineTimeout(_ limit: Duration) -> DeskError {
        let seconds = Int(limit.components.seconds)
        return DeskError(.timeout, "Docker did not answer within \(seconds) seconds", recovery: "Docker may be stuck: restart the machine, then try again")
    }

    /// An error answer of the Engine API, mapped to the closest code.
    static func dockerAPI(status: Int, message: String) -> DeskError {
        let text = message.isEmpty ? "Docker answered \(status)" : message
        switch status {
        case 404:
            return DeskError(notFoundCode(message), text)
        case 409: return DeskError(.inUse, text)
        case 400: return DeskError(.invalidInput, text)
        case 403: return DeskError(.permissionDenied, text)
        default: return DeskError(.commandFailed, text)
        }
    }
}

extension DeskError {
    /// The code of a 404 from the engine's own wording (its message starts with the kind of thing it missed).
    /// The container, image, volume or network name inside the message never decides: a container called `volume-backup` is a container.
    static func notFoundCode(_ message: String) -> Code {
        let lower = message.lowercased()
        if lower.hasPrefix("no such container") { return .containerNotFound }
        if lower.hasPrefix("no such image") { return .imageNotFound }
        if lower.hasPrefix("network "), lower.hasSuffix(" not found") { return .networkNotFound }
        if lower.hasPrefix("no such network") { return .networkNotFound }
        // `get <name>: no such volume` and `no such volume`: the phrase closes the message after the name.
        if lower.hasSuffix(": no such volume") || lower.hasPrefix("no such volume") { return .volumeNotFound }
        return .containerNotFound
    }
}

/// Decodes Docker's `{"message": "..."}` error bodies.
enum DockerErrorBody {
    private struct Body: Decodable { let message: String }

    static func message(from bytes: [UInt8]) -> String {
        if let body = try? JSONDecoder().decode(Body.self, from: Data(bytes)) { return body.message }
        return String(decoding: bytes, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
