import Foundation

/// Which engines this Mac can give a new machine (D-039): Krunkit when every piece is there, else Apple Virtualization with the first
/// missing piece in plain words. Read once per app run and on a Retry (`EngineClient.capability`).
public struct EngineCapability: Equatable, Hashable, Codable, Sendable {
    /// The first piece Krunkit lacks, in the order they are checked.
    public enum Missing: String, Equatable, Hashable, Codable, Sendable, CaseIterable {
        /// Not checked (tests, previews, a read still running): Apple Virtualization, no reason shown.
        case notChecked
        case appleSilicon
        case macOS
        case colima
        /// `limactl info` does not list `krunkit` in `vmTypes`.
        case limaDriver
        /// Everything else is there; the `krunkit` program is not found.
        case krunkit
    }

    /// nil: eligible, new machines use Krunkit.
    public var missing: Missing?
    /// `krunkit --version`, e.g. `1.3.2`.
    public var krunkitVersion: String?
    /// Rosetta for Linux works with Apple Virtualization on this Mac (Apple silicon).
    public var rosetta: Bool
    /// Homebrew's `brew`, when found (Install Krunkit runs it); nil: the command is shown to copy.
    public var brewPath: String?

    public init(missing: Missing?, krunkitVersion: String? = nil, rosetta: Bool = false, brewPath: String? = nil) {
        self.missing = missing
        self.krunkitVersion = krunkitVersion
        self.rosetta = rosetta
        self.brewPath = brewPath
    }

    /// Not checked: what tests and previews get unless they say otherwise (the recommended machine reads as before D-039).
    public static let notChecked = EngineCapability(missing: .notChecked)
    /// Every piece is there (fakes and surfaces).
    public static let eligible = EngineCapability(missing: nil, krunkitVersion: "1.3.2", rosetta: true, brewPath: "/opt/homebrew/bin/brew")
    /// An Apple silicon Mac without the krunkit program (fakes and surfaces).
    public static let krunkitMissing = EngineCapability(missing: .krunkit, rosetta: true, brewPath: "/opt/homebrew/bin/brew")

    public var isEligible: Bool { missing == nil }
    /// The engine of a new machine.
    public var defaultVMType: VMType { isEligible ? .krunkit : .vz }
    /// Install Krunkit is offered: only the program is missing.
    public var canInstallKrunkit: Bool { missing == .krunkit }

    /// Why Krunkit is not the default, in plain words; nil when eligible or not checked.
    public var reason: String? {
        switch missing {
        case nil, .notChecked?: nil
        case .appleSilicon?: "Needs an Apple silicon Mac"
        case .macOS?: "Needs macOS 14"
        case .colima?: "Needs Colima 0.10 or later"
        case .limaDriver?: "Lima has no Krunkit driver"
        case .krunkit?: "Krunkit isn't installed"
        }
    }

    /// Whether an engine can be chosen for a new machine, and why not.
    public func unavailableReason(_ type: VMType) -> String? {
        switch type {
        case .krunkit: isEligible ? nil : (reason ?? "Not available on this Mac")
        case .vz, .qemu: nil
        }
    }

    /// The command Install Krunkit runs.
    public static let installCommand = "brew install krunkit"
}

/// The words of the engines (D-039, words §5): one name per engine everywhere, the badge's short name, one line of what it is for.
public enum EngineWords {
    /// "Lightweight (Krunkit)", "Compatibility (Apple Virtualization)", "Advanced (QEMU)".
    public static func name(_ type: VMType) -> String {
        switch type {
        case .krunkit: "Lightweight (Krunkit)"
        case .vz: "Compatibility (Apple Virtualization)"
        case .qemu: "Advanced (QEMU)"
        }
    }

    /// The row's badge: "Krunkit", "VZ", "QEMU".
    public static func badge(_ type: VMType) -> String {
        switch type {
        case .krunkit: "Krunkit"
        case .vz: "VZ"
        case .qemu: "QEMU"
        }
    }

    /// The caption's short form: "Lightweight engine (Krunkit)", "Apple Virtualization engine", "QEMU engine".
    public static func caption(_ type: VMType) -> String {
        switch type {
        case .krunkit: "Lightweight engine (Krunkit)"
        case .vz: "Apple Virtualization engine"
        case .qemu: "QEMU engine"
        }
    }

    /// What each engine is for, one line.
    public static func purpose(_ type: VMType) -> String {
        switch type {
        case .krunkit: "Gives unused memory back to your Mac. Best for arm64 images."
        case .vz: "Runs Intel (amd64) images with Rosetta. Faster folder sharing."
        case .qemu: "Other architectures and older setups. Slower."
        }
    }

    /// The explanation line under the caption, before create.
    public static let krunkitLine = "Gives unused memory back to your Mac. Intel-only images and folder sharing are slower."
    /// The popover behind the (i): what Krunkit gives and what it costs (no reclaim number: none is measured).
    public static let krunkitDetails = [
        "Unused memory goes back to your Mac while the machine keeps running.",
        "Intel-only (amd64) images run through emulation: slower, and some may not work. Rosetta is not available with this engine.",
        "Sharing folders from your Mac is slower than with Apple Virtualization (big source trees, file watching).",
        "Read-only folder shares are not a security boundary.",
    ]
    public static let useVZ = "Use Apple Virtualization instead"
    /// Next to the disabled Create while Krunkit is the choice but not installed (EV2-08).
    public static let blockedReason = "Install Krunkit or use Apple Virtualization to create the machine."
    public static let useKrunkit = "Use Krunkit instead"
    public static let vzLine = "Runs Intel (amd64) images with Rosetta."
    /// Edit of an existing machine.
    public static let fixedNote = "The engine is chosen when a machine is created. Make a new machine to use another."
    public static let installKrunkit = "Install Krunkit"
    /// The lines of a `brew install krunkit` (Homebrew 4's shape), for the fakes and the pictures.
    public static let sampleBrewLines = [
        "==> Tapping slp/krunkit",
        "==> Fetching downloads for: krunkit",
        "==> Fetching dependencies for slp/krunkit/krunkit: libkrun-efi, virglrenderer",
        "==> Pouring libkrun-efi--1.19.4.arm64_sequoia.bottle.tar.gz",
        "==> Pouring krunkit--1.3.2.arm64_sequoia.bottle.tar.gz",
        "🍺  /opt/homebrew/Cellar/krunkit/1.3.2: 9 files, 1.4MB",
    ]
}
