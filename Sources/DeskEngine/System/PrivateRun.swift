import Foundation

/// A run that is not the person's real use (a fake backend, a test, a `cdesk` flow, a smoke run on the fakes): it keeps its settings in a
/// private suite, never registers the login item with the system (a stand-in records the call) and never saves window restoration.
/// Recognised by `DESK_SETTINGS_SUITE`, `DESK_NO_DEFAULT_COLIMA=1`, or a COLIMA_HOME / HOME under `/tmp/dk-`.
public enum PrivateRun {
    public static let suiteVariable = "DESK_SETTINGS_SUITE"
    public static let testSuitePrefix = "cx.castle.colima-desk.test-"

    public static func isPrivate(_ variables: [String: String]) -> Bool {
        if let suite = variables[suiteVariable], !suite.isEmpty { return true }
        if variables["DESK_NO_DEFAULT_COLIMA"] == "1" { return true }
        return [variables["COLIMA_HOME"], variables["HOME"]].contains { path in
            guard let path else { return false }
            return path.hasPrefix("/tmp/dk-") || path.hasPrefix("/private/tmp/dk-")
        }
    }

    /// The settings suite of a run: the real one only for a run that is not private.
    public static func settingsSuite(_ variables: [String: String]) -> String {
        guard isPrivate(variables) else { return SettingsStore.suiteName }
        if let suite = variables[suiteVariable], !suite.isEmpty, suite != SettingsStore.suiteName { return suite }
        let basis = variables["COLIMA_HOME"] ?? variables["HOME"] ?? "private"
        return testSuitePrefix + String(SHA256Hex.hex(basis).prefix(12))
    }

    /// The login item of a run: the system's for the person's real use, a recording stand-in (a file in the private home) otherwise.
    public static func loginItem(_ variables: [String: String], home: String) -> any LoginItemControlling {
        isPrivate(variables) ? RecordingLoginItem(folder: home) : SMAppServiceLoginItem()
    }
}

/// A stand-in for launch at login: keeps the state in `<folder>/.desk-login-item` and appends every call to `.desk-login-item.log`.
public struct RecordingLoginItem: LoginItemControlling {
    private let state: URL
    private let log: URL

    public init(folder: String) {
        state = URL(fileURLWithPath: folder).appendingPathComponent(".desk-login-item")
        log = URL(fileURLWithPath: folder).appendingPathComponent(".desk-login-item.log")
    }

    public func status() async -> LoginItemStatus {
        (try? String(contentsOf: state, encoding: .utf8)) == "on" ? .enabled : .disabled
    }

    public func setEnabled(_ enabled: Bool) async throws {
        try? FileManager.default.createDirectory(at: state.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? (enabled ? "on" : "off").write(to: state, atomically: true, encoding: .utf8)
        if !FileManager.default.fileExists(atPath: log.path) { try? Data().write(to: log) }
        if let handle = try? FileHandle(forWritingTo: log) {
            _ = try? handle.seekToEnd()
            try? handle.write(contentsOf: Data("setEnabled(\(enabled))\n".utf8))
            try? handle.close()
        }
    }
}
