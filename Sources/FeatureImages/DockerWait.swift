import CastleDesign
import DeskKit
import Foundation
import SwiftUI

// T12, the gap between Colima saying running and Docker answering: the page keeps the calm starting state ("Starting default…" with the
// step "Starting Docker…" and the time so far) until its first list or error, never a blank page or Loading.
// The same file sits in FeatureImages, FeatureVolumes and FeatureNetworks (a Feature cannot import another), so keep the copies equal.

/// The page waits for the machine's Docker after a start (or after Docker refused while Colima says running).
struct DockerWait: Equatable, Sendable {
    var machine: String
    /// When the start began (the time so far counts from it).
    var since: Date
    /// Docker's first refusal during the wait (the `patience` counts from it).
    var firstRefusal: Date?

    init(machine: String, since: Date, firstRefusal: Date? = nil) {
        self.machine = machine
        self.since = since
        self.firstRefusal = firstRefusal
    }

    /// How often the page asks Docker again while it waits.
    static let retryEvery = Duration.seconds(1)
    /// How long Docker may refuse after a start before the page shows the error (longer than `ResourcePhase.quietAfterStop`: a start's Docker
    /// can take a while to answer).
    static let patience: TimeInterval = 60

    /// Follows the engine state: a start or create seen (`seen`, kept by the page) that ends running becomes the wait; nil otherwise.
    /// `seen` changes only while the machine starts, so pages that never see a start keep their state as it was.
    static func follow(_ engine: EngineState, seen: inout DockerWait?, now: @autoclosure () -> Date) -> DockerWait? {
        switch engine {
        case let .starting(machine, progress), let .creating(machine, progress):
            if seen?.machine != machine { seen = DockerWait(machine: machine, since: now().addingTimeInterval(-progress.elapsed)) }
            return nil
        case let .running(machine):
            defer { if seen != nil { seen = nil } }
            return seen?.machine == machine ? seen : nil
        default:
            if seen != nil { seen = nil }
            return nil
        }
    }

    /// Whether the wait still holds for `engine`: the same machine, still running.
    func holds(_ engine: EngineState) -> Bool { engine == .running(machine: machine) }

    /// After Docker refused at `now`: the wait with its first refusal, or nil once Docker refused for longer than `patience` (the page shows the error).
    func refused(at now: Date) -> DockerWait? {
        var next = self
        next.firstRefusal = firstRefusal ?? now
        return now.timeIntervalSince(next.firstRefusal ?? now) < Self.patience ? next : nil
    }

    /// The starting state as the engine-off view draws it.
    func kind(now: Date) -> EngineOffKind {
        .starting(machine: machine, step: MachineStep.docker.runningTitle, elapsed: ElapsedText.format(now.timeIntervalSince(since)))
    }
}

/// The starting state while the page waits for Docker (`<prefix>-engine-starting`, the same view and words as the start itself).
struct DockerWaitPage: View {
    let wait: DockerWait
    let noun: String
    let idPrefix: String
    @Environment(\.isStaticRender) private var isStatic

    var body: some View {
        if isStatic {
            EngineOffView(kind: wait.kind(now: wait.since.addingTimeInterval(9)), noun: noun, idPrefix: idPrefix)
        } else {
            TimelineView(.periodic(from: .now, by: 1)) { context in
                EngineOffView(kind: wait.kind(now: context.date), noun: noun, idPrefix: idPrefix)
            }
        }
    }
}
