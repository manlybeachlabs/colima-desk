// swift-tools-version: 6.2
// Colima Desk: a native macOS app for Colima, built on the Castle GUI framework.
// Every target is declared here once; each job fills only its own folder. The arrows between targets are enforced by
// Scripts/check-layering.py, and the targets that may link The Composable Architecture by Scripts/check-tca-targets.py.
import PackageDescription

let tca: Target.Dependency = .product(name: "ComposableArchitecture", package: "swift-composable-architecture")
let swiftTerm: Target.Dependency = .product(name: "SwiftTerm", package: "SwiftTerm")
let argumentParser: Target.Dependency = .product(name: "ArgumentParser", package: "swift-argument-parser")
/// Sparkle 2 (MIT): the app's updater, linked by the app target only. Scripts/build-app.sh embeds it in Contents/Frameworks.
let sparkle: Target.Dependency = .product(name: "Sparkle", package: "Sparkle")

/// The page features: each is a TCA reducer and its views over DeskKit clients.
let featureNames = [
    "FeatureShell", "FeatureContainers", "FeatureMachines", "FeatureImages", "FeatureVolumes", "FeatureNetworks",
    "FeatureKubernetes", "FeatureMonitor", "FeatureCommands", "FeatureSettings", "FeatureFirstRun", "FeatureMenuBar", "FeatureAbout",
    "FeatureMigrate",
]
let features: [Target.Dependency] = featureNames.map { .target(name: $0) }

let featureTargets: [Target] = featureNames.map {
    .target(name: $0, dependencies: ["DeskKit", "CastleDesign", "DeskTerminal", "DeskFiles", tca])
}
let featureTests: [Target] = featureNames.map {
    .testTarget(name: "\($0)Tests", dependencies: [.target(name: $0), "DeskKit", "DeskFakes", tca])
}

let package = Package(
    name: "ColimaDesk",
    platforms: [.macOS(.v26)],
    products: [
        .executable(name: "ColimaDesk", targets: ["ColimaDesk"]),
        .executable(name: "cdesk", targets: ["DeskCLIMain"]),
        .executable(name: "CastleUIRender", targets: ["CastleUIRender"]),
        .executable(name: "fake-colima", targets: ["FakeColimaMain"]),
        .executable(name: "fake-dockerd", targets: ["FakeDockerdMain"]),
        .executable(name: "fake-kubectl", targets: ["FakeKubectlMain"]),
    ],
    dependencies: [
        .package(url: "https://github.com/pointfreeco/swift-composable-architecture", from: "1.26.0"),
        .package(url: "https://github.com/migueldeicaza/SwiftTerm", exact: "1.20.0"),
        .package(url: "https://github.com/apple/swift-argument-parser", from: "1.5.0"),
        // Pinned to the release Calendar Desk ships (checks the feed, verifies the EdDSA signatures, installs after Install Update).
        .package(url: "https://github.com/sparkle-project/Sparkle", exact: "2.10.1"),
    ],
    targets: [
        // Design system (Castle names): pure SwiftUI, no TCA.
        .target(name: "CastleDesign", resources: [.process("Resources")]),
        // Domain models, client interfaces, adapter ports, navigation. Every other app target builds on it.
        .target(name: "DeskKit", dependencies: [tca]),
        // The in-memory fake world behind every client (previews, snapshots, `--backend fake`).
        .target(name: "DeskFakes", dependencies: ["DeskKit", tca]),
        // Adapters to the Colima CLI, the Docker Engine API and kubectl (implements DeskKit ports). No TCA.
        .target(name: "DeskEngine", dependencies: ["DeskKit"]),
        // In-process backend: store, poller, operation queue, live clients.
        .target(name: "DeskBackend", dependencies: ["DeskKit", "DeskEngine", tca]),
        // The `cdesk` command line on the same backend. No TCA.
        .target(name: "DeskCLI", dependencies: ["DeskKit", "DeskBackend", argumentParser]),
        // Terminal view over a DeskKit TerminalSession (SwiftTerm). No TCA.
        .target(name: "DeskTerminal", dependencies: ["DeskKit", "CastleDesign", swiftTerm]),
        // The Files tab (a container's, a volume's through a helper container, an image's): a TCA feature over ArchiveClient, shared by the pages.
        .target(name: "DeskFiles", dependencies: ["DeskKit", "CastleDesign", tca]),
        // A fake Docker Engine on a unix socket (development only; nothing app-side).
        .target(name: "FakeDockerEngine"),
    ]
    + featureTargets
    + [
        .executableTarget(name: "ColimaDesk", dependencies: ["DeskKit", "DeskFakes", "DeskBackend", "DeskTerminal", "DeskFiles", "CastleDesign", tca, sparkle] + features,
                         exclude: ["AppIcon"],   // AppIcon/ColimaDesk.icns: Scripts/build-app.sh copies it into the bundle (CFBundleIconFile)
                         // The app finds Sparkle.framework in Contents/Frameworks; a bare build (tests, swift run) next to the program.
                         linkerSettings: [.unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks",
                                                        "-Xlinker", "-rpath", "-Xlinker", "@executable_path"])]),
        .executableTarget(name: "DeskCLIMain", dependencies: ["DeskCLI"]),
        .executableTarget(name: "CastleUIRender", dependencies: ["DeskKit", "DeskFakes", "DeskTerminal", "DeskFiles", "CastleDesign", tca] + features),
        .executableTarget(name: "FakeColimaMain"),
        .executableTarget(name: "FakeDockerdMain", dependencies: ["FakeDockerEngine"]),
        .executableTarget(name: "FakeKubectlMain"),

        // The app root's own behaviour (first-run navigation, quit question, window count, settings applied).
        .testTarget(name: "ColimaDeskTests", dependencies: ["ColimaDesk", "DeskKit", "DeskFakes", tca] + features),
        .testTarget(name: "CastleDesignTests", dependencies: ["CastleDesign"]),
        .testTarget(name: "DeskKitTests", dependencies: ["DeskKit", "DeskFakes", tca]),
        .testTarget(name: "DeskFakesTests", dependencies: ["DeskFakes", "DeskKit", tca]),
        .testTarget(name: "DeskEngineTests", dependencies: ["DeskEngine", "DeskKit"], exclude: ["DockerGolden", "KubeGolden", "ImagesGolden", "Colima/Golden", "StatsGolden"]),
        .testTarget(name: "DeskBackendTests", dependencies: ["DeskBackend", "DeskKit"]),
        .testTarget(name: "DeskCLITests", dependencies: ["DeskCLI", "DeskKit"]),
        .testTarget(name: "DeskTerminalTests", dependencies: ["DeskTerminal", "DeskKit"]),
        .testTarget(name: "DeskFilesTests", dependencies: ["DeskFiles", "DeskKit", "DeskFakes", tca]),
        .testTarget(
            name: "FakeDockerEngineTests",
            dependencies: ["FakeDockerEngine"],
            exclude: ["Golden", "ColimaDesktopCopy/LICENSE-colima-desktop", "ColimaDesktopCopy/README.md"]
        ),
    ]
    + featureTests
)
