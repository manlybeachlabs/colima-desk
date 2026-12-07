import AppKit
import SwiftUI

/// The brand kit's art (Colima Desk brand kit 1.0: the green llama on a white tile): the app icon for About and first run, the menu bar
/// template. The files live in this target's resources (`Resources/AppIcon*.png`, `Resources/MenuBarTemplate*.png`); the app bundle's own
/// icon is `Sources/ColimaDesk/AppIcon/ColimaDesk.icns` (Scripts/build-app.sh).
public enum BrandArt {
    /// SwiftPM's bundle of this target, looked up without `Bundle.module` (which stops the process when the bundle is missing): beside the
    /// executable (swift run, the renderer, tests), in the app's Resources (Scripts/build-app.sh copies it there), or the main bundle.
    static let bundle: Bundle? = {
        let name = "ColimaDesk_CastleDesign.bundle"
        var places: [URL] = []
        if let resources = Bundle.main.resourceURL { places.append(resources.appendingPathComponent(name)) }
        places.append(Bundle.main.bundleURL.appendingPathComponent(name))
        if let executable = Bundle.main.executableURL { places.append(executable.deletingLastPathComponent().appendingPathComponent(name)) }
        // The bundle (or test bundle) this code is linked into, and the folder beside it (SwiftPM's build folder under tests).
        let own = Bundle(for: BundleFinder.self)
        if let resources = own.resourceURL { places.append(resources.appendingPathComponent(name)) }
        places.append(own.bundleURL.deletingLastPathComponent().appendingPathComponent(name))
        for bundle in Bundle.allBundles + Bundle.allFrameworks {
            places.append(bundle.bundleURL.deletingLastPathComponent().appendingPathComponent(name))
        }
        for place in places { if let bundle = Bundle(url: place) { return bundle } }
        return nil
    }()

    /// The app icon (256 and 512 px: crisp up to 256 pt); nil when the resources are missing (the views then draw a plain tile).
    public static let appIcon: NSImage? = bundle?.image(forResource: "AppIcon")

    /// The menu bar's llama (18 x 18 pt, 1x and 2x), a template image so the system tints it for a light or dark menu bar.
    public static let menuBarTemplate: NSImage? = {
        guard let image = bundle?.image(forResource: "MenuBarTemplate") else { return nil }
        image.isTemplate = true
        return image
    }()
}

private final class BundleFinder {}

/// The app's icon at a size (About's header, first run's welcome): the brand kit's llama tile, never an SF Symbol.
public struct AppIconView: View {
    let size: CGFloat
    @Environment(\.palette) private var p
    public init(size: CGFloat) { self.size = size }

    public var body: some View {
        Group {
            if let icon = BrandArt.appIcon {
                Image(nsImage: icon).resizable().interpolation(.high).aspectRatio(contentMode: .fit)
            } else {
                RoundedRectangle(cornerRadius: size * 0.22, style: .continuous).fill(p.accentSoft)
            }
        }
        .frame(width: size, height: size)
        .accessibilityElement()
        .accessibilityLabel("Colima Desk icon")
        .accessibilityAddTraits(.isImage)
    }
}
