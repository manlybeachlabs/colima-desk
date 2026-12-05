// Adapted from colima-desktop (MIT), Copyright (c) 2026 Miro Hudak: SystemServices (SMAppServiceLoginItem).
import DeskKit
import Foundation
import ServiceManagement

/// What launch at login can be.
public enum LoginItemStatus: Equatable, Sendable {
    case enabled, disabled, requiresApproval
}

/// Launch at login behind a port: the app uses `SMAppServiceLoginItem`, tests a fake.
public protocol LoginItemControlling: Sendable {
    func status() async -> LoginItemStatus
    /// Registers or unregisters; registering what is enabled and unregistering what is off are no-ops.
    func setEnabled(_ enabled: Bool) async throws
}

/// `SMAppService.mainApp` (macOS 13+).
public struct SMAppServiceLoginItem: LoginItemControlling {
    public init() {}

    static func map(_ status: SMAppService.Status) -> LoginItemStatus {
        switch status {
        case .enabled: .enabled
        case .requiresApproval: .requiresApproval
        // `.notFound` is what a never registered app reports: off, not unsupported.
        case .notRegistered, .notFound: .disabled
        @unknown default: .disabled
        }
    }

    public func status() async -> LoginItemStatus { Self.map(SMAppService.mainApp.status) }

    public func setEnabled(_ enabled: Bool) async throws {
        let service = SMAppService.mainApp
        let status = service.status
        if enabled {
            if status != .enabled { try service.register() }
        } else if status == .enabled || status == .requiresApproval {
            try await service.unregister()
        }
    }
}
