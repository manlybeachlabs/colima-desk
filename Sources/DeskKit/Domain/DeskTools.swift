import Foundation

/// The command-line tools Colima Desk needs (D-040): Colima, the docker command, and Krunkit on Macs that can use it. Each is one Homebrew
/// formula of the same name; first run lists them in one place and installs the missing ones only when the person presses Install.
public enum DeskTool: String, Equatable, Hashable, Codable, Sendable, CaseIterable {
    case colima, docker, krunkit

    /// The Homebrew formula (`brew install <formula>`).
    public var formula: String { rawValue }

    public var title: String {
        switch self {
        case .colima: "Colima"
        case .docker: "Docker command"
        case .krunkit: "Krunkit"
        }
    }

    /// One plain line on why Colima Desk needs it.
    public var why: String {
        switch self {
        case .colima: "Runs the Linux machines that hold your containers."
        case .docker: "The docker command Colima uses, and the one you type in Terminal."
        case .krunkit: "The lightweight engine: memory goes back to your Mac."
        }
    }

    /// Krunkit can be skipped for Apple Virtualization; the others are required.
    public var isOptional: Bool { self == .krunkit }
}

/// What this Mac has of the tools, read on first run and on Check Again: each found tool's path and version, whether Krunkit applies to this
/// Mac (D-039: Apple silicon, macOS 14 or later, Lima's krunkit driver), and Homebrew's `brew` when found.
public struct ToolReport: Equatable, Hashable, Codable, Sendable {
    public struct Found: Equatable, Hashable, Codable, Sendable {
        public var path: String
        public var version: String?
        public init(path: String, version: String? = nil) {
            self.path = path
            self.version = version
        }
    }

    public var found: [DeskTool: Found]
    /// Krunkit is listed (this Mac can use it).
    public var krunkitEligible: Bool
    public var brewPath: String?

    public init(found: [DeskTool: Found] = [:], krunkitEligible: Bool = false, brewPath: String? = nil) {
        self.found = found
        self.krunkitEligible = krunkitEligible
        self.brewPath = brewPath
    }

    /// The tools listed on this Mac, in order: Colima, Docker command, then Krunkit when eligible.
    public var tools: [DeskTool] { krunkitEligible ? DeskTool.allCases : [.colima, .docker] }

    public func isInstalled(_ tool: DeskTool) -> Bool { found[tool] != nil }

    /// The listed tools that are not installed, in order.
    public var missing: [DeskTool] { tools.filter { !isInstalled($0) } }

    /// Every tool found, no Krunkit row (tests and previews that do not set tools; not an eligible Mac).
    public static let allInstalled = ToolReport(found: [
        .colima: Found(path: "/opt/homebrew/bin/colima", version: "0.10.3"),
        .docker: Found(path: "/opt/homebrew/bin/docker", version: "28.5.1"),
    ], brewPath: "/opt/homebrew/bin/brew")
    /// A new Apple silicon Mac with Homebrew and nothing else (surfaces and tests).
    public static let nothingInstalled = ToolReport(found: [:], krunkitEligible: true, brewPath: "/opt/homebrew/bin/brew")
    /// Colima and docker installed, Krunkit missing on an eligible Mac (the common case).
    public static let krunkitMissing = ToolReport(found: allInstalled.found, krunkitEligible: true, brewPath: "/opt/homebrew/bin/brew")
}

/// The words of the tools step (§5 words: plain, short, the person's verbs).
public enum ToolWords {
    public static let title = "What Colima Desk needs"
    public static let lead = "Unlike Docker Desktop and OrbStack, Colima Desk uses free command-line tools you install once with Homebrew."
    public static let install = "Install with Homebrew"
    public static let noBrew = "Homebrew isn't installed. Install it first, then the tools, in Terminal:"
    /// Homebrew's own install command, as brew.sh shows it. The app never downloads or runs it.
    public static let homebrewInstallCommand = #"/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)""#
    public static let optional = "Optional"
    public static let skipped = "Skipped: new machines use Apple Virtualization."

    /// `brew install colima docker`: the missing formulas, in order.
    public static func brewInstallCommand(_ tools: [DeskTool]) -> String {
        "brew install " + tools.map(\.formula).joined(separator: " ")
    }

    /// "0.10.3 · /opt/homebrew/bin/colima".
    public static func foundLine(_ found: ToolReport.Found) -> String {
        [found.version, found.path].compactMap { $0 }.joined(separator: " · ")
    }

    /// The lines of a `brew install <formula>` (Homebrew 4's shape), for the fakes and the pictures.
    public static func sampleBrewLines(_ tool: DeskTool) -> [String] {
        switch tool {
        case .krunkit: EngineWords.sampleBrewLines
        case .colima: [
            "==> Fetching downloads for: colima",
            "==> Fetching dependencies for colima: lima",
            "==> Pouring lima--2.0.1.arm64_tahoe.bottle.tar.gz",
            "==> Pouring colima--0.10.3.arm64_tahoe.bottle.tar.gz",
            "🍺  /opt/homebrew/Cellar/colima/0.10.3: 11 files, 31.2MB",
        ]
        case .docker: [
            "==> Fetching downloads for: docker",
            "==> Fetching dependencies for docker: docker-completion",
            "==> Pouring docker-completion--28.5.1.all.bottle.tar.gz",
            "==> Pouring docker--28.5.1.arm64_tahoe.bottle.tar.gz",
            "🍺  /opt/homebrew/Cellar/docker/28.5.1: 13 files, 39.8MB",
        ]
        }
    }
}
