@testable import DeskCLI
import Testing

/// cdesk --version says the app's version (it ships inside Colima Desk.app), not a number written in the source.
@Suite struct CDeskVersionTests {
    @Test func CASE_CDESK_01_version_reads_the_app_bundle() {
        #expect(CDeskVersion.version(info: ["CFBundleShortVersionString": "0.2.2", "CFBundleVersion": "702"]) == "0.2.2 (702)")
        #expect(CDeskVersion.version(info: ["CFBundleShortVersionString": "0.2.2"]) == "0.2.2")
        #expect(CDeskVersion.version(info: [:]) == "dev")
    }
}
