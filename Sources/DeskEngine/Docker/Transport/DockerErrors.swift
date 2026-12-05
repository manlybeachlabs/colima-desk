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

    /// An error answer of the Engine API, mapped to the closest code.
    static func dockerAPI(status: Int, message: String) -> DeskError {
        let text = message.isEmpty ? "Docker answered \(status)" : message
        switch status {
        case 404:
            let lower = message.lowercased()
            let code: Code = lower.contains("image") ? .imageNotFound : lower.contains("volume") ? .volumeNotFound
                : lower.contains("network") ? .networkNotFound : .containerNotFound
            return DeskError(code, text)
        case 409: return DeskError(.inUse, text)
        case 400: return DeskError(.invalidInput, text)
        case 403: return DeskError(.permissionDenied, text)
        default: return DeskError(.commandFailed, text)
        }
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
