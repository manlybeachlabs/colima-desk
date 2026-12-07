import DeskKit
import Foundation

/// The About page's words (D-041, synthesis §5 voice: plain, short, sentence case, every sentence ends with a stop).
/// CastleDesign has its own `AboutWords` (the About window's): outside this module name this one `FeatureAbout.AboutWords`.
public enum AboutWords {
    public static let title = "About"
    public static let appName = "Colima Desk"
    public static func versionLine(_ version: String) -> String {
        "Version \(version.isEmpty ? "…" : version) · Free and open source (\(Brand.license))"
    }
    public static let whatsNew = "What's new"
    public static let copyVersionInfo = "Copy version info"
    public static let copied = "Copied version info: versions only, no file paths or names."
    /// The button under the header that opens the open source parts (moved from the Settings About tab, EV2-11: one About).
    public static let licences = "Licences…"

    /// What the app is (the landing site's words, colima-desk.github.io), under the header.
    public static let appLead = "A native Mac app for Colima: your machines, containers, images and Kubernetes in one window, one click away."
    public static let appIndependent = "Colima Desk is an independent project and is not affiliated with the Colima project, Docker or OrbStack."
    public static let appMaker = "Made by \(Brand.name)."

    public static let colimaHeading = "About Colima"
    public static let colimaLead = "Colima is a free, open-source program that runs Docker on your Mac inside small Linux machines. "
        + "Colima Desk is a window on Colima: it runs the colima command for you, so the machines you see here are the same ones "
        + "colima list shows in Terminal."
    public static let colimaPoints = [
        "Docker Desktop and OrbStack run one engine for everything. With Colima each machine has its own Docker, with its own "
            + "containers, images and volumes; docker commands go to one machine at a time.",
        "No account, no licence, no subscription.",
        "Machines use Apple Virtualization or the lightweight Krunkit engine.",
    ]
    public static let installedHeading = "Installed"
    public static let notInstalled = "Not installed"
    public static let installed = "Installed"

    public static let brandHeading = "Made by \(Brand.name)"
    public static let brandLine = "More free apps for your Mac."
}
