import Foundation
import Testing
@testable import ColimaDesk

/// m3-rev-4-01: dev, test and smoke runs do not save window restoration to the person's account.
@Suite struct AppPrivateRunTests {
    @Test func CASE_ROOT_20_privateRunsKeepWindowsOffTheAccount() {
        var fake = LaunchOptions(); fake.backend = .fake
        var live = LaunchOptions(); live.backend = .live
        #expect(RootClients.windowRestorationOff(fake, environment: [:]))
        #expect(RootClients.windowRestorationOff(live, environment: ["DESK_NO_DEFAULT_COLIMA": "1"]))
        #expect(RootClients.windowRestorationOff(live, environment: ["COLIMA_HOME": "/tmp/dk-x/colima"]))
        #expect(!RootClients.windowRestorationOff(live, environment: ["HOME": "/Users/someone"]))
    }
}
