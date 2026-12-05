import SwiftUI

/// One picture the snapshot renderer (`CastleUIRender`) takes: a view of a page or sheet in a named fake scenario.
/// Each feature lists its surfaces in its `Surfaces.swift`; the renderer installs the scenario's fake world as the
/// dependencies before it calls `make`. It lives in DeskKit so features need no extra arrow.
public struct SnapshotSurface: Identifiable, Sendable {
    /// Stable id, also the file name of the picture: `<page>.<state>`, for example `containers.list-busy`.
    public let id: String
    /// The fake scenario the surface is drawn in.
    public var scenario: Scenario
    /// The window or sheet size in points.
    public var width: Double
    public var height: Double
    /// Builds the view (called on the main actor, inside the scenario's dependencies).
    public let make: @MainActor @Sendable () -> AnyView

    public init(id: String, scenario: Scenario = .busy20, width: Double = 1040, height: Double = 680, make: @escaping @MainActor @Sendable () -> AnyView) {
        self.id = id
        self.scenario = scenario
        self.width = width
        self.height = height
        self.make = make
    }
}
