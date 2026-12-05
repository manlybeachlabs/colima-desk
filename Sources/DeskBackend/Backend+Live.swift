import DeskEngine
import DeskKit
import Foundation

extension Backend {
    /// The backend of the app and `cdesk`, on the DeskEngine adapters. The environment chooses the executables and homes (COLIMA_PATH,
    /// COLIMA_HOME, KUBECONFIG), so the same code runs on the fake Colima of the tests. Adapters that have not landed yet stay nil and
    /// their calls answer in plain words (Colima not installed, kubectl missing, host not set up).
    public static func live(environment: [String: String] = ProcessInfo.processInfo.environment, policy: PollPolicy = .standard) -> Backend {
        // The Colima (ENG-T2) and host (ENG-T6) adapters plug in here when they merge.
        let colimaPath = environment["COLIMA_PATH"]
        return Backend(colima: nil, docker: Backend.liveDocker, kube: KubectlAdapter.discover(environment: environment, colimaPath: colimaPath),
                       system: nil, policy: policy)
    }
}
